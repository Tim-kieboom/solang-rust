//! The type of each item of the crate that is checked.

use ast::Mutable;
use ast::{AliasKind, ArrayKind, Constness, Safety, Semantics, ThisType};
use collect::DefId;
use faults::Faultable;
use hir::{FunctionKind, Item, ItemKind};
use std::collections::{HashMap, HashSet};
use thir::{ConstKey, ConstValue, ExpressionKind, OperatorResolution, Type, TypeId};
use utils::collections::shared_str::{SharedStr, SharedStrFactory};
use utils::{collections::array::Arr, span::Span};
use vocab::Ident;
use vocab::InternalType;
use vocab::{Literal, StringKind};

use crate::{
    Checker, STANDARD_CRATE, TypeFault, TypeFaultKind,
    body::{ConstLocal, Context},
    traits::{Container, names_of},
};

/// What default values belong to.
#[derive(Debug, Clone, Copy)]
enum Defaults {
    /// each sees the parameters before it (GRAMMAR 5.38)
    Parameters,
    Fields,
}

/// What a method of a trait or an impl gets from what it is written in.
pub(crate) struct Member {
    pub(crate) receiver: TypeId,
    /// the type parameters of the impl, which come before those of the method
    pub(crate) before: Arr<Ident>,
    pub(crate) before_bounds: Vec<thir::Bounds>,
    /// `This`, of a method of a trait, and that trait
    pub(crate) after: Option<(Ident, DefId)>,
}

/// Whether `written` is `impl Trait`, or a reference to it.
pub(crate) fn opaque(written: &hir::Type) -> bool {
    match &written.kind {
        hir::TypeKind::Opaque(_) => true,
        hir::TypeKind::Ref { inner, .. } => opaque(inner),
        _ => false,
    }
}

/// Whether type parameters may say `= Type` here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeDefaults {
    Allowed,
    Refused,
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The type of `item`, or `None` for an item that has none or that cannot be typed.
    pub(crate) fn item_type(&mut self, item: &'a Item) -> Option<thir::Item> {
        match &item.kind {
            ItemKind::Function(function) => self.function_item(item.def, function),
            ItemKind::Struct(declaration) => {
                let structure = self.structure_of(item.def)?;
                let fields = declaration
                    .fields
                    .iter()
                    .zip(&*structure.fields)
                    .map(|(declared, typed)| (declared.default, typed.r#type));
                let scope = vec![(item.def, structure.generics.clone())];
                self.with_parameters(scope, |checker| {
                    checker.default_values(item.def, None, Defaults::Fields, fields);
                });
                Some(thir::Item::Struct(structure))
            }
            ItemKind::Alias(alias) => {
                let target = self.alias_target(item.def, item.span);
                Some(thir::Item::Alias(thir::Alias {
                    alias: alias.alias,
                    generics: names_of(&alias.generics),
                    r#type: target,
                }))
            }
            ItemKind::Global(global) => Some(thir::Item::Global(self.global(item.def, global))),
            ItemKind::Enum(_) => self.enum_of(item.def).map(thir::Item::Enum),
            ItemKind::Trait(declaration) => {
                self.trait_item(item.def, declaration, item.span);
                None
            }
            ItemKind::Implementation(implementation) => {
                self.implementation_item(item.def, implementation, item.span);
                None
            }
            ItemKind::Error => None,
        }
    }

    /// A function with its signature, its body and its default values.
    fn function_item(&mut self, def: DefId, function: &hir::Function) -> Option<thir::Item> {
        let signature = self.signature_of(def)?;
        let scope = self.scope_of(def, &function.generics);
        let outer = std::mem::replace(&mut self.bounds, signature.bounds.clone());
        self.with_parameters(scope, |checker| {
            checker.function_body(def, function.body, &signature);
            let parameters = function
                .parameters
                .iter()
                .zip(&*signature.parameters)
                .map(|(declared, typed)| (declared.default, typed.r#type));
            checker.default_values(def, signature.receiver, Defaults::Parameters, parameters);
        });
        self.bounds = outer;
        Some(thir::Item::Function(signature))
    }

    /// Types a method of a trait or an impl, which no walk over the items comes to by itself.
    pub(crate) fn member_item(&mut self, def: DefId) {
        let Some(item) = self.item_of(def) else {
            return;
        };
        let ItemKind::Function(function) = &item.kind else {
            return;
        };
        if let Some(typed) = self.function_item(def, function) {
            self.thir.insert(def, typed);
        }
    }

    /// The body of a function, when it has one that lowered.
    fn function_body(
        &mut self,
        def: DefId,
        body: Option<hir::BodyId>,
        signature: &thir::Signature,
    ) {
        let Some(source) = body.and_then(|body| self.body_of(body)) else {
            return;
        };
        let parameters: Vec<_> = signature
            .parameters
            .iter()
            .map(|parameter| Some(parameter.r#type))
            .collect();
        let context = Context {
            captures: Default::default(),
            def,
            receiver: signature.receiver,
            this: signature.this.clone(),
            parameters,
            lifetimes: self.body_lifetimes(def),
            expected: Some(signature.return_type),
            safety: signature.safety,
        };
        let reported = self.faults.len();
        let outer = std::mem::take(&mut self.per_instance);
        let (body, _) = self.check_body(source, context);
        if std::mem::replace(&mut self.per_instance, outer) {
            // what is wrong with it shows in its instances
            self.faults.truncate(reported);
            self.thir.insert_template(def);
            return;
        }
        if self.is_const_function(def) || self.is_constant(def) {
            self.check_const_calls(&body);
        }
        self.thir.insert_body(def, body);
    }

    /// The body of the template `def` with `arguments` as its type parameters.
    pub(crate) fn instance_body(&mut self, def: DefId, arguments: &[TypeId]) {
        let Some(item) = self.item_of(def) else {
            return;
        };
        let ItemKind::Function(function) = &item.kind else {
            return;
        };
        // what is wrong with the signature was said when the crate was typed
        let reported = self.faults.len();
        let Some(signature) = self.signature_of(def) else {
            return;
        };
        self.faults.truncate(reported);
        let Some(source) = function.body.and_then(|body| self.body_of(body)) else {
            return;
        };
        let parameters = signature
            .parameters
            .iter()
            .map(|parameter| Some(self.substitute(parameter.r#type, arguments)))
            .collect();
        let receiver = signature
            .receiver
            .map(|receiver| self.substitute(receiver, arguments));
        let this = signature.this.clone().map(|mut this| {
            this.r#type = self.substitute(this.r#type, arguments);
            this
        });
        let return_type = self.substitute(signature.return_type, arguments);
        let typed_this = this.clone();
        let context = Context {
            captures: Default::default(),
            def,
            receiver,
            this,
            parameters,
            lifetimes: self.body_lifetimes(def),
            expected: Some(return_type),
            safety: signature.safety,
        };
        let scope = self.scope_of(def, &function.generics);
        self.instance = arguments.to_vec();
        let (body, _) = self.with_parameters(scope, |checker| checker.check_body(source, context));
        self.instance = Vec::new();
        if self.is_const_function(def) || self.is_constant(def) {
            self.check_const_calls(&body);
        }
        let parameters = signature
            .parameters
            .iter()
            .map(|parameter| thir::Parameter {
                r#type: self.substitute(parameter.r#type, arguments),
                ..parameter.clone()
            })
            .collect::<Vec<_>>();
        let signature = thir::Signature {
            generics: Default::default(),
            bounds: Arr::new(),
            receiver,
            this: typed_this,
            parameters: Arr::from_vec(parameters),
            return_type,
            ..signature
        };
        self.thir.insert_instance(thir::Instance {
            def,
            arguments: arguments.into(),
            signature,
            body,
        });
    }

    /// The default values of the parameters of a function or the fields of a struct, each with the type of
    /// what it is the default of.
    fn default_values(
        &mut self,
        def: DefId,
        receiver: Option<TypeId>,
        of: Defaults,
        values: impl Iterator<Item = (Option<hir::BodyId>, TypeId)>,
    ) {
        let values: Vec<_> = values.collect();
        for (position, &(default, expected)) in values.iter().enumerate() {
            let Some(source) = default.and_then(|default| self.body_of(default)) else {
                continue;
            };
            // `message impl Display = ""`: only the default could say what the type is
            let expected = if matches!(self.thir.types().get(expected), Type::Parameter { .. }) {
                let literal = default.and_then(|default| self.literal_default(default));
                if literal.is_none() {
                    let what = "a default for a parameter whose type is a type parameter";
                    self.unsupported::<()>(what, source.span());
                }
                literal
            } else {
                Some(expected)
            };
            let context = Context {
                captures: Default::default(),
                def,
                receiver,
                this: None,
                lifetimes: self.body_lifetimes(def),
                // a default of a parameter sees those before it; a field has none
                parameters: match of {
                    Defaults::Parameters => values[..position]
                        .iter()
                        .map(|(_, r#type)| Some(*r#type))
                        .collect(),
                    Defaults::Fields => Vec::new(),
                },
                expected,
                safety: Safety::Safe,
            };
            let (body, _) = self.check_body(source, context);
            self.thir.insert_default(def, position, body);
        }
    }

    /// The type of a default that is a literal of one type whatever is expected: it decides the type of a
    /// parameter like `message impl Display = ""`.
    /// The base of a `distinct` type, which it is cast from and to; a limited type has no such cast in.
    pub(crate) fn base_of(&mut self, r#type: TypeId, span: Span) -> Option<TypeId> {
        let Type::Named { def, arguments } = self.thir.types().get(r#type) else {
            return None;
        };
        let (def, arguments) = (*def, arguments.to_vec());
        // the types of C and the pointers have casts of their own (GRAMMAR 5.21 and 5.31)
        let own = [self.language.ptr, self.language.ptr_mut].contains(&Some(def))
            || self.language.c_types.contains_key(&def);
        if own {
            return None;
        }
        match self.item_of(def).map(|item| &item.kind) {
            Some(ItemKind::Alias(alias))
                if alias.alias == AliasKind::Distinct
                    && alias.generics.parameters.len() == arguments.len() => {}
            _ => return None,
        }
        let base = self.alias_target(def, span);
        Some(self.substitute(base, &arguments))
    }

    pub(crate) fn literal_default(&mut self, default: hir::BodyId) -> Option<TypeId> {
        let body = self.body_of(default)?;
        let hir::ExpressionKind::Literal(literal) = &body.expression(body.value()).kind else {
            return None;
        };
        let primitive = match literal {
            Literal::String(string) if string.kind == StringKind::Plain => {
                let inner = self.thir.intern(Type::named(self.language.str?));
                return Some(self.thir.intern(Type::Reference {
                    mutable: Mutable::Immut,
                    inner,
                }));
            }
            Literal::Bool(_) => InternalType::Bool,
            Literal::Char(_) => InternalType::Char,
            _ => return None,
        };
        Some(self.thir.intern(Type::Primitive(primitive)))
    }

    fn global(&mut self, def: DefId, global: &hir::Global) -> TypeId {
        self.typing.push(def);
        let (r#type, body) = self.typed_global(def, global);
        self.typing.pop();
        if let Some(body) = body {
            self.check_const_calls(&body);
            self.thir.insert_body(def, body);
        }
        r#type
    }

    /// The type of a constant, the written one or that of its value, and its typed value.
    fn typed_global(&mut self, def: DefId, global: &hir::Global) -> (TypeId, Option<thir::Body>) {
        let written = global
            .r#type
            .as_ref()
            .filter(|written| written.kind != hir::TypeKind::Infer)
            .map(|written| {
                self.undeclared_in_body(written, &[]);
                self.lower_type(written, None)
            });
        let Some(source) = self.body_of(global.value) else {
            return (written.unwrap_or(TypeId::ERROR), None);
        };
        let context = Context {
            captures: Default::default(),
            def,
            receiver: None,
            this: None,
            parameters: Vec::new(),
            lifetimes: Vec::new(),
            expected: written,
            safety: Safety::Safe,
        };
        let (body, value) = self.check_body(source, context);
        (written.unwrap_or(value), Some(body))
    }

    pub(crate) fn is_distinct(&self, def: DefId) -> bool {
        matches!(
            self.item_of(def).map(|item| &item.kind),
            Some(ItemKind::Alias(alias)) if alias.alias == AliasKind::Distinct
        )
    }

    pub(crate) fn is_function(&self, def: DefId) -> bool {
        matches!(
            self.item_of(def).map(|item| &item.kind),
            Some(hir::ItemKind::Function(_))
        )
    }

    pub(crate) fn is_global(&self, def: DefId) -> bool {
        matches!(
            self.item_of(def).map(|item| &item.kind),
            Some(ItemKind::Global(_))
        )
    }

    /// The type of the constant `def` where it is used, which may be before it is typed, and in another crate.
    /// What is wrong with it is reported where it is declared.
    pub(crate) fn global_type(&mut self, def: DefId) -> TypeId {
        if let Some(&known) = self.global_types.get(&def) {
            return known;
        }
        let Some(item) = self.item_of(def) else {
            return TypeId::ERROR;
        };
        let ItemKind::Global(global) = &item.kind else {
            return TypeId::ERROR;
        };
        let written = global
            .r#type
            .as_ref()
            .filter(|written| written.kind != hir::TypeKind::Infer);
        // without a written type the value says it, which may need this constant again
        if written.is_none()
            && let Some(start) = self.typing.iter().position(|typed| *typed == def)
        {
            self.cycles.push(self.typing[start..].to_vec());
            return TypeId::ERROR;
        }
        let reported = self.faults.len();
        let r#type = self.with_parameters(Vec::new(), |checker| {
            let bounds = std::mem::take(&mut checker.bounds);
            let r#type = match written {
                Some(written) => checker.lower_type(written, None),
                None => {
                    checker.typing.push(def);
                    let (r#type, _) = checker.typed_global(def, global);
                    checker.typing.pop();
                    r#type
                }
            };
            checker.bounds = bounds;
            r#type
        });
        self.faults.truncate(reported);
        self.global_types.insert(def, r#type);
        r#type
    }

    /// The value of the length written as the body `length`, when it has been worked out.
    pub(crate) fn array_length(&mut self, length: hir::BodyId) -> Option<u64> {
        if length.owner().krate() == self.thir.krate()
            && let Some(source) = self.body_of(length)
        {
            let key = ConstKey {
                body: length,
                expression: source.value(),
                instance: self.instance.clone(),
                substitutions: Vec::new(),
            };
            let context = Context {
                captures: Default::default(),
                def: length.owner(),
                receiver: None,
                this: None,
                parameters: Vec::new(),
                lifetimes: Vec::new(),
                expected: Some(self.thir.intern(Type::Primitive(InternalType::Uint))),
                safety: Safety::Safe,
            };
            self.with_parameters(Vec::new(), |checker| {
                let bounds = std::mem::take(&mut checker.bounds);
                checker.type_query(source, key, context, &HashMap::new());
                checker.bounds = bounds;
            });
        }
        let source = self.body_of(length)?;
        let key = ConstKey {
            body: length,
            expression: source.value(),
            instance: self.instance.clone(),
            substitutions: Vec::new(),
        };
        match self.values.get(&key) {
            Some(Some(ConstValue::Uint(value))) => u64::try_from(*value).ok(),
            _ => None,
        }
    }

    /// Types the expression of `key` as `const` code of its own, the first time, and puts it in the THIR when
    /// its value is not known. Gives its type; `None` when it has a fault.
    pub(crate) fn type_query(
        &mut self,
        source: &'a hir::Body,
        key: ConstKey,
        context: Context<'a>,
        constants: &HashMap<hir::LocalId, ConstLocal>,
    ) -> Option<TypeId> {
        if let Some(r#type) = self.typed_queries.get(&key) {
            return *r#type;
        }
        // none while it is typed, so that what needs it again ends here
        self.typed_queries.insert(key.clone(), None);
        let reported = self.faults.len();
        let outer = std::mem::take(&mut self.per_instance);
        let (body, r#type) =
            self.check_expression(source, key.expression, context, Some(constants));
        self.check_const_calls(&body);
        let dependent = self.per_instance || self.depends_on_parameter(&body);
        self.per_instance = outer || dependent;
        if dependent {
            return None;
        }
        // what names nothing was said by the stage before this one
        let unknown = body
            .expressions()
            .any(|expression| expression.r#type == TypeId::ERROR);
        if unknown || self.faults.len() > reported {
            return None;
        }
        self.typed_queries.insert(key.clone(), Some(r#type));
        if !self.values.contains_key(&key) {
            self.thir.insert_query(key, body);
        }
        Some(r#type)
    }

    fn depends_on_parameter(&self, body: &thir::Body) -> bool {
        body.expressions().any(|expression| {
            // `sizeOf<T>()` holds its type and has another of its own
            if let ExpressionKind::SizeOf(of) = expression.kind
                && self.mentions_parameter(of)
            {
                return true;
            }
            let generics = match &expression.kind {
                ExpressionKind::Call { generics, .. } => Some(generics),
                _ => None,
            };
            generics
                .into_iter()
                .flat_map(|generics| generics.iter())
                .chain([&expression.r#type])
                .any(|r#type| self.mentions_parameter(*r#type))
        })
    }

    pub(crate) fn mentions_parameter(&self, r#type: TypeId) -> bool {
        match self.thir.types().get(r#type) {
            Type::Parameter { .. } | Type::Associated { .. } | Type::Counted { .. } => true,
            Type::Reference { inner, .. } | Type::Pointer(inner) => self.mentions_parameter(*inner),
            Type::Array { element, .. } => self.mentions_parameter(*element),
            Type::Named { arguments, .. } | Type::Tuple(arguments) => {
                arguments.iter().any(|it| self.mentions_parameter(*it))
            }
            _ => false,
        }
    }

    /// Whether the compiler works out what the body of `def` gives, so that what it does is done when
    /// compiling.
    pub(crate) fn is_evaluated(&self, def: DefId) -> bool {
        self.is_global(def) || self.is_constant(def) || self.is_const_function(def)
    }

    /// `ConstCycle` for the constants whose types need each other, once for each circle of them.
    pub(crate) fn report_cycles(&mut self) {
        let mut said = HashSet::new();
        for cycle in std::mem::take(&mut self.cycles) {
            let Some(&first) = cycle.iter().min() else {
                continue;
            };
            if first.krate() != self.thir.krate() || cycle.iter().any(|def| said.contains(def)) {
                continue;
            }
            said.extend(cycle);
            if let Some(item) = self.item_of(first) {
                self.report(TypeFaultKind::ConstCycle, item.span);
            }
        }
    }

    /// Whether `def` is a `const` function: its own modifier, or that of the `impl const` it is in.
    fn is_const_function(&self, def: DefId) -> bool {
        let Some(ItemKind::Function(function)) = self.item_of(def).map(|item| &item.kind) else {
            return false;
        };
        function.constness == Constness::Const
            || matches!(
                self.container(def),
                Some(Container::Implementation(_, implementation))
                    if implementation.constness == Constness::Const
            )
    }

    /// `const` code calls `const` functions only (GRAMMAR 5.13). The grammar names no fault for another, so it
    /// is not supported.
    fn check_const_calls(&mut self, body: &thir::Body) {
        // `std` is trusted: its `panic` writes and unwinds, which the evaluator does
        if self.is_standard(self.thir.krate()) {
            return;
        }
        for expression in body.expressions() {
            let function = match &expression.kind {
                ExpressionKind::Call { function, .. } => *function,
                ExpressionKind::Binary {
                    resolution: OperatorResolution::TraitMethod(function),
                    ..
                }
                | ExpressionKind::Unary {
                    resolution: OperatorResolution::TraitMethod(function),
                    ..
                }
                | ExpressionKind::AssignOperator {
                    resolution: OperatorResolution::TraitMethod(function),
                    ..
                } => *function,
                _ => continue,
            };
            if !self.is_constant(function) && !self.is_const_function(function) {
                let what = "a call of a function that is not `const` in `const` code";
                self.unsupported::<()>(what, expression.span);
            }
        }
    }

    pub(crate) fn is_standard(&self, krate: ast::CrateId) -> bool {
        self.program
            .crates
            .get(krate)
            .is_some_and(|map| &**map.crate_name() == STANDARD_CRATE)
    }

    pub(crate) fn signature(
        &mut self,
        def: DefId,
        function: &hir::Function,
        span: Span,
        member: Option<Member>,
    ) -> Option<thir::Signature> {
        if function.asyncness.is_async() {
            return self.unsupported("`async`", span);
        }
        if !function.contracts.is_empty() {
            return self.unsupported("a contract", span);
        }

        let generics = self.type_parameters(&function.generics, TypeDefaults::Allowed, span)?;

        let (receiver, this) = match (&function.kind, &member) {
            (FunctionKind::Cast { .. }, Some(member)) => (Some(member.receiver), None),
            (FunctionKind::Cast { r#type }, None) => (Some(self.lower_head(r#type, None)), None),
            // what the method is written in says what it is of
            (FunctionKind::Method { this, .. }, Some(member)) => (
                Some(member.receiver),
                self.this_parameter(this.ty, member.receiver),
            ),
            (FunctionKind::Normal | FunctionKind::Constant, Some(member)) => {
                (Some(member.receiver), None)
            }
            (FunctionKind::Normal | FunctionKind::Constant, None) => (None, None),
            (FunctionKind::Method { r#type, this }, None) => {
                let receiver = self.lower_head(r#type, None);
                let this = self.this_parameter(this.ty, receiver);
                (Some(receiver), this)
            }
        };
        // the type parameters: those of the impl, those written, those of `impl Trait`, then `This`
        let written = generics.len();
        let before = member.as_ref().map_or(0, |member| member.before.len());
        let mut bounds: Vec<_> = member
            .as_ref()
            .map_or_else(Vec::new, |member| member.before_bounds.to_vec());
        for parameter in &*function.generics.parameters {
            let mut asked = self.bounds_of(&parameter.bounds);
            asked.callable = self.callable_of(&parameter.bounds, receiver);
            let index = bounds.len();
            asked.arguments = self.bound_arguments(&parameter.bounds, index, &parameter.name);
            bounds.push(asked);
        }
        let mut unnamed = Vec::new();
        let parameters = function
            .parameters
            .iter()
            .map(|parameter| thir::Parameter {
                name: parameter.name.clone(),
                mutable: parameter.mutable,
                r#type: self.parameter_type(
                    &parameter.r#type,
                    receiver,
                    before + written,
                    &mut unnamed,
                ),
            })
            .collect::<Vec<_>>();
        // a cast gives what it is a cast of, and that of the base is built in
        let return_type = match (&function.kind, receiver) {
            (FunctionKind::Cast { .. }, Some(receiver)) => {
                let base = self.base_of(receiver, span);
                if base.is_some_and(|base| matches!(&*parameters, [one] if one.r#type == base)) {
                    let name = self.type_name(receiver).into();
                    self.report(TypeFaultKind::DuplicateItem { name }, span);
                }
                receiver
            }
            _ => match &function.return_type.kind {
                // not for a method of an impl of a trait, whose result the trait says
                hir::TypeKind::Opaque(bounds) if !self.implements_trait(def) => {
                    let count = before + written + unnamed.len();
                    let span = function.return_type.span;
                    self.opaque_return(def, bounds, receiver, count, span)
                }
                _ => self.lower_type(&function.return_type, receiver),
            },
        };
        if function.foreign.is_some() {
            for (written, parameter) in function.parameters.iter().zip(&parameters) {
                self.c_compatible(parameter.r#type, written.r#type.span);
            }
            self.c_compatible(return_type, function.return_type.span);
        }

        let own = member.as_ref().map_or(0, |member| member.before.len());
        for (at, parameter) in function.generics.parameters.iter().enumerate() {
            if let Some(default) = &parameter.default {
                let default = self.lower_type(default, receiver);
                if let Some(bounds) = bounds.get_mut(own + at) {
                    bounds.default = Some(default);
                }
            }
        }

        let mut names: Vec<_> = member
            .as_ref()
            .map_or_else(Vec::new, |member| member.before.to_vec());
        names.extend(generics.iter().cloned());
        let name = Ident::new(&mut SharedStrFactory::default(), "impl", span);
        names.extend(std::iter::repeat_n(name, unnamed.len()));
        bounds.extend(unnamed);
        if let Some((name, r#trait)) = member.and_then(|member| member.after) {
            // `This`, then the parameters of the trait, which its bound on `This` names
            let of_trait = match self.is_generic_trait(r#trait) {
                true => self.trait_parameter_names(r#trait),
                false => Vec::new(),
            };
            let first = names.len() + 1;
            let arguments = of_trait
                .iter()
                .enumerate()
                .map(|(at, name)| {
                    let index = (first + at) as u32;
                    let name = name.str.clone();
                    self.thir.intern(Type::Parameter { index, name })
                })
                .collect::<Vec<_>>();
            names.push(name);
            bounds.push(thir::Bounds {
                arguments: match arguments.is_empty() {
                    true => Arr::new(),
                    false => Arr::from_vec(vec![(r#trait, Arr::from_vec(arguments))]),
                },
                callable: None,
                default: None,
                traits: Arr::from_vec(vec![r#trait]),
                size: thir::Size::MaybeUnsized,
            });
            bounds.extend(of_trait.iter().map(|_| thir::Bounds {
                traits: Arr::new(),
                arguments: Arr::new(),
                size: thir::Size::MaybeUnsized,
                callable: None,
                default: None,
            }));
            names.extend(of_trait);
        }
        let generics = Arr::from_vec(names);
        let bounds = Arr::from_vec(bounds);
        Some(thir::Signature {
            name: function.name.clone(),
            generics,
            bounds,
            receiver,
            this,
            parameters: Arr::from_vec(parameters),
            return_type,
            safety: function
                .foreign
                .as_ref()
                .map_or(function.safety, |foreign| foreign.safety),
            foreign: function.foreign.clone(),
            borrowing: None,
        })
    }

    /// The names of the type parameters of an item, when all of them can be typed.
    /// The names of the type parameters, after the faults of what cannot be typed about them.
    pub(crate) fn type_parameters(
        &mut self,
        generics: &hir::Generics,
        defaults: TypeDefaults,
        span: Span,
    ) -> Option<Arr<Ident>> {
        for parameter in &*generics.parameters {
            if defaults == TypeDefaults::Refused && parameter.default.is_some() {
                return self.unsupported("a default type argument", span);
            }
            if let Some(bound) = parameter
                .bounds
                .iter()
                .find(|bound| !self.is_maybe_sized(bound) && !self.is_bound(bound))
            {
                return self.unsupported("a bound that is no trait without arguments", bound.span);
            }
        }
        Some(Arr::from_vec(
            generics
                .parameters
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect(),
        ))
    }

    fn trait_parameter_names(&self, r#trait: DefId) -> Vec<Ident> {
        match self.item_of(r#trait).map(|item| &item.kind) {
            Some(ItemKind::Trait(declaration)) => names_of(&declaration.generics).to_vec(),
            _ => Vec::new(),
        }
    }

    /// Whether `bound` is one that can be asked: a trait without arguments, or a `Fn(..)`.
    pub(crate) fn is_bound(&self, bound: &hir::Type) -> bool {
        matches!(bound.kind, hir::TypeKind::Function { .. }) || self.trait_of(bound).is_some()
    }

    /// What `written`, the bounds of one type parameter, asks. `Sized` itself is what every type has here.
    pub(crate) fn bounds_of(&self, written: &[hir::Type]) -> thir::Bounds {
        let size = match written.iter().any(|bound| self.is_maybe_sized(bound)) {
            true => thir::Size::MaybeUnsized,
            false => thir::Size::Sized,
        };
        let traits = written
            .iter()
            .filter_map(|bound| self.trait_of(bound).map(|(def, _)| def))
            .filter(|def| self.language.sized != Some(*def))
            .collect();
        thir::Bounds {
            traits: Arr::from_vec(traits),
            arguments: Arr::new(),
            size,
            callable: None,
            default: None,
        }
    }

    /// The `Fn(A) R`, `FnMut` or `FnOnce` among the bounds `written`.
    pub(crate) fn callable_of(
        &mut self,
        written: &[hir::Type],
        receiver: Option<TypeId>,
    ) -> Option<thir::Callable> {
        // of several, the one that asks the most
        let (kind, parameters, return_type) = written
            .iter()
            .filter_map(|bound| match &bound.kind {
                hir::TypeKind::Function {
                    kind,
                    asyncness: ast::Asyncness::Sync,
                    parameters,
                    return_type,
                } => {
                    let kind = match kind {
                        hir::FunctionTraitKind::Fn => thir::CallKind::Fn,
                        hir::FunctionTraitKind::FnMut => thir::CallKind::FnMut,
                        hir::FunctionTraitKind::FnOnce => thir::CallKind::FnOnce,
                    };
                    Some((kind, parameters, return_type))
                }
                _ => None,
            })
            .min_by_key(|(kind, ..)| *kind)?;
        let parameters = parameters
            .iter()
            .map(|parameter| self.lower_type(parameter, receiver))
            .collect::<Vec<_>>();
        let result = match return_type {
            Some(written) => self.lower_type(written, receiver),
            None => self.thir.intern(Type::Primitive(vocab::InternalType::None)),
        };
        Some(thir::Callable {
            kind,
            parameters: Arr::from_vec(parameters),
            result,
        })
    }

    pub(crate) fn parameter_bounds(&self, generics: &hir::Generics) -> Vec<thir::Bounds> {
        generics
            .parameters
            .iter()
            .map(|parameter| self.bounds_of(&parameter.bounds))
            .collect()
    }

    /// The type of a parameter. `impl Trait` is a type parameter without a name (GRAMMAR 3): `unnamed` gets
    /// its bounds, `first` is the index of the first of them.
    fn parameter_type(
        &mut self,
        written: &hir::Type,
        receiver: Option<TypeId>,
        first: usize,
        unnamed: &mut Vec<thir::Bounds>,
    ) -> TypeId {
        match &written.kind {
            hir::TypeKind::Opaque(bounds) => {
                if bounds
                    .iter()
                    .any(|bound| !self.is_maybe_sized(bound) && !self.is_bound(bound))
                {
                    return self.unsupported_type("this `impl` bound", written.span);
                }
                let index = (first + unnamed.len()) as u32;
                let mut asked = self.bounds_of(bounds);
                asked.callable = self.callable_of(bounds, receiver);
                unnamed.push(asked);
                self.thir.intern(Type::Parameter {
                    index,
                    name: SharedStr::new("impl"),
                })
            }
            hir::TypeKind::Ref { mutable, inner, .. } if opaque(inner) => {
                let inner = self.parameter_type(inner, receiver, first, unnamed);
                self.thir.intern(Type::Reference {
                    mutable: *mutable,
                    inner,
                })
            }
            _ => self.lower_type(written, receiver),
        }
    }

    pub(crate) fn structure(
        &mut self,
        declaration: &hir::Struct,
        span: Span,
    ) -> Option<thir::Struct> {
        let generics = self.type_parameters(&declaration.generics, TypeDefaults::Refused, span)?;
        if self
            .parameter_bounds(&declaration.generics)
            .iter()
            .any(|bounds| !bounds.traits.is_empty())
        {
            return self.unsupported("a bound on a type parameter of a struct", span);
        }
        if declaration.semantics == Semantics::Shared {
            return self.unsupported("`shared struct`", span);
        }
        let fields = declaration
            .fields
            .iter()
            .map(|field| thir::Field {
                name: field.name.clone(),
                r#type: self.lower_type(&field.r#type, None),
            })
            .collect();
        Some(thir::Struct {
            generics,
            fields: Arr::from_vec(fields),
        })
    }

    /// Reports a type that C does not have (GRAMMAR 5.21). The primitives of a fixed width, `bool` and the C
    /// types are all there is for now.
    fn c_compatible(&mut self, r#type: TypeId, span: Span) {
        let kind = match self.thir.types().get(r#type) {
            // these three differ from their namesakes in C
            Type::Primitive(InternalType::Int) => Some(("int", "CInt")),
            Type::Primitive(InternalType::Uint) => Some(("uint", "CUInt")),
            Type::Primitive(InternalType::Char) => Some(("char", "CChar")),
            Type::Primitive(_) | Type::Error => return,
            // `Ptr<T>` and `PtrMut<T>` are C pointers whatever they point at
            Type::Named { def, .. }
                if Some(*def) == self.language.ptr || Some(*def) == self.language.ptr_mut =>
            {
                return;
            }
            Type::Named { def, .. } if self.language.c_types.contains_key(def) => return,
            _ => None,
        };
        if let Some((r#type, suggested)) = kind {
            let kind = TypeFaultKind::NotCType { r#type, suggested };
            self.faults.push(TypeFault::new_error(kind, span));
            return;
        }
        if self.owns_memory(r#type) {
            let r#type = self.type_name(r#type).into();
            let fault = TypeFault::new_error(TypeFaultKind::NotFfiSafe { r#type }, span);
            self.faults.push(fault);
        } else {
            self.unsupported_type("this type in the signature of a foreign function", span);
        }
    }

    /// Whether the type is, or is a reference to, text or an array whose size is not part of it: `str`, `[dyn]T`
    /// and the like, which C has no form of.
    fn owns_memory(&mut self, r#type: TypeId) -> bool {
        match *self.thir.types().get(r#type) {
            Type::Reference { inner, .. } => self.owns_memory(inner),
            Type::Array { kind, .. } => !matches!(kind, ArrayKind::Fixed(_)),
            Type::Named { def, .. }
                if Some(def) == self.language.str || Some(def) == self.language.dyn_array =>
            {
                true
            }
            Type::Named { def, .. } => {
                match self.item_of(def).map(|item| (&item.kind, item.span)) {
                    Some((ItemKind::Alias(_), span)) => {
                        let target = self.alias_target(def, span);
                        self.owns_memory(target)
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// `this`, `mut this`, `&this` or `&mut this`; `None` for a function without one.
    fn this_parameter(&mut self, written: ThisType, receiver: TypeId) -> Option<thir::This> {
        if written == ThisType::NONE {
            return None;
        }
        let mutable = ast::Mutable::from_keyword(written.contains(ThisType::HAS_MUT));
        let this = if written.contains(ThisType::HAS_REF) {
            let reference = Type::Reference {
                mutable,
                inner: receiver,
            };
            thir::This {
                mutable: ast::Mutable::Immut,
                r#type: self.thir.intern(reference),
            }
        } else {
            thir::This {
                mutable,
                r#type: receiver,
            }
        };
        Some(this)
    }
}

/// The methods of traits and impls: their block is what is (not) typed, not each of them.
pub(crate) fn block_members<'a>(
    items: impl Iterator<Item = &'a Item>,
) -> impl Iterator<Item = DefId> {
    items.flat_map(|item| match &item.kind {
        ItemKind::Trait(declaration) => declaration.methods.iter().copied(),
        ItemKind::Implementation(implementation) => implementation.members.iter().copied(),
        _ => [].iter().copied(),
    })
}
