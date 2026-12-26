//! The type of each item of the crate that is checked.

use ast::{ArrayKind, Constness, Safety, Semantics, ThisType};
use collect::DefId;
use faults::Faultable;
use hir::{FunctionKind, Item, ItemKind};
use std::collections::HashSet;
use thir::{ExpressionKind, OperatorResolution, Type, TypeId};
use utils::collections::shared_str::{SharedStr, SharedStrFactory};
use utils::{collections::array::Arr, span::Span};
use vocab::Ident;
use vocab::InternalType;

use crate::{
    Checker, STANDARD_CRATE, TypeFault, TypeFaultKind,
    body::Context,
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
        if matches!(function.kind, FunctionKind::Constant) {
            self.literal_value(function);
        }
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
        if let Some(receiver) = signature.receiver
            && signature.this.is_some()
            && let Some(item) = self.item_of(def)
        {
            self.field_method_clash(receiver, signature.name.as_str(), item.span);
        }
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
            .map(|parameter| parameter.r#type)
            .collect();
        let context = Context {
            def,
            receiver: signature.receiver,
            this: signature.this.clone(),
            parameters,
            lifetimes: self.body_lifetimes(def),
            expected: Some(signature.return_type),
            safety: signature.safety,
        };
        let (body, _) = self.check_body(source, context);
        if self.is_const_function(def) {
            self.check_const_calls(&body);
        }
        self.thir.insert_body(def, body);
    }

    /// There is no constant evaluator yet, so the value of an associated constant has to be a literal, maybe
    /// under `-` or `!`, which gives the same at compile time and when it runs.
    fn literal_value(&mut self, constant: &hir::Function) {
        let Some(body) = constant.body.and_then(|body| self.body_of(body)) else {
            return;
        };
        if !is_literal(body, body.value()) {
            let what = "a constant whose value is not a literal";
            self.unsupported::<()>(what, body.span());
        }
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
                let what = "a default for a parameter whose type is a type parameter";
                self.unsupported::<()>(what, source.span());
                None
            } else {
                Some(expected)
            };
            let context = Context {
                def,
                receiver,
                this: None,
                lifetimes: self.body_lifetimes(def),
                // a default of a parameter sees those before it; a field has none
                parameters: match of {
                    Defaults::Parameters => values[..position]
                        .iter()
                        .map(|(_, r#type)| *r#type)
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

    /// The value of the length written as the body `length`, when it has been worked out. The body is typed
    /// the first time, as `const` code that gives a `uint`.
    pub(crate) fn array_length(&mut self, length: hir::BodyId) -> Option<u64> {
        if length.owner().krate() == self.thir.krate() && !self.typed_lengths.contains_key(&length)
        {
            // false while it is typed, so that a type in it that needs it again ends here
            self.typed_lengths.insert(length, false);
            let typed = self.type_length(length);
            self.typed_lengths.insert(length, typed);
        }
        self.lengths.get(&length).copied().flatten()
    }

    /// Whether the length could be typed, so that it can be worked out.
    fn type_length(&mut self, length: hir::BodyId) -> bool {
        let Some(source) = self.body_of(length) else {
            return false;
        };
        let reported = self.faults.len();
        let context = Context {
            def: length.owner(),
            receiver: None,
            this: None,
            parameters: Vec::new(),
            lifetimes: Vec::new(),
            expected: Some(self.thir.intern(Type::Primitive(InternalType::Uint))),
            safety: Safety::Safe,
        };
        let body = self.with_parameters(Vec::new(), |checker| {
            let bounds = std::mem::take(&mut checker.bounds);
            let (body, _) = checker.check_body(source, context);
            checker.check_const_calls(&body);
            checker.bounds = bounds;
            body
        });
        // what names nothing was said by the stage before this one
        let unknown = body
            .expressions()
            .any(|expression| expression.r#type == TypeId::ERROR);
        if unknown || self.faults.len() > reported {
            return false;
        }
        self.thir.insert_length(length, body);
        true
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

    fn is_standard(&self, krate: ast::CrateId) -> bool {
        self.program
            .crates
            .get(krate)
            .is_some_and(|map| &**map.crate_name() == STANDARD_CRATE)
    }

    pub(crate) fn signature(
        &mut self,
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

        let generics = self.type_parameters(&function.generics, span)?;

        let (receiver, this) = match (&function.kind, &member) {
            (FunctionKind::Cast { .. }, _) => return self.unsupported("a cast function", span),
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
        bounds.extend(self.parameter_bounds(&function.generics));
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
        let return_type = self.lower_type(&function.return_type, receiver);
        if function.foreign.is_some() {
            for (written, parameter) in function.parameters.iter().zip(&parameters) {
                self.c_compatible(parameter.r#type, written.r#type.span);
            }
            self.c_compatible(return_type, function.return_type.span);
        }

        let mut names: Vec<_> = member
            .as_ref()
            .map_or_else(Vec::new, |member| member.before.to_vec());
        names.extend(generics.iter().cloned());
        let name = Ident::new(&mut SharedStrFactory::default(), "impl", span);
        names.extend(std::iter::repeat_n(name, unnamed.len()));
        bounds.extend(unnamed);
        if let Some((name, r#trait)) = member.and_then(|member| member.after) {
            names.push(name);
            bounds.push(thir::Bounds {
                traits: Arr::from_vec(vec![r#trait]),
                size: thir::Size::MaybeUnsized,
            });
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
        span: Span,
    ) -> Option<Arr<Ident>> {
        for parameter in &*generics.parameters {
            if parameter.default.is_some() {
                return self.unsupported("a default type argument", span);
            }
            if let Some(bound) = parameter
                .bounds
                .iter()
                .find(|bound| !self.is_maybe_sized(bound) && self.trait_of(bound).is_none())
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

    /// What `written`, the bounds of one type parameter, asks. `Sized` itself is what every type has here.
    pub(crate) fn bounds_of(&self, written: &[hir::Type]) -> thir::Bounds {
        let size = match written.iter().any(|bound| self.is_maybe_sized(bound)) {
            true => thir::Size::MaybeUnsized,
            false => thir::Size::Sized,
        };
        let traits = written
            .iter()
            .filter_map(|bound| self.trait_of(bound).map(|(def, _)| def))
            .filter(|def| {
                self.definition(*def)
                    .is_none_or(|definition| &**definition.name() != "Sized")
            })
            .collect();
        thir::Bounds {
            traits: Arr::from_vec(traits),
            size,
        }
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
                    .any(|bound| !self.is_maybe_sized(bound) && self.trait_of(bound).is_none())
                {
                    return self.unsupported_type("this `impl` bound", written.span);
                }
                let index = (first + unnamed.len()) as u32;
                let bounds = self.bounds_of(bounds);
                unnamed.push(bounds);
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
        let generics = self.type_parameters(&declaration.generics, span)?;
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

/// Whether the expression is a literal, maybe under `-` or `!`.
fn is_literal(body: &hir::Body, expression: hir::ExpressionId) -> bool {
    match &body.expression(expression).kind {
        hir::ExpressionKind::Literal(_) => true,
        hir::ExpressionKind::Unary { operand, .. } => is_literal(body, *operand),
        hir::ExpressionKind::Block(block) => {
            block.statements.is_empty() && block.tail.is_some_and(|tail| is_literal(body, tail))
        }
        _ => false,
    }
}
