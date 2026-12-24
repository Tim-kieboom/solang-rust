//! The type of each item of the crate that is checked.

use ast::{ArrayKind, Constness, Semantics, ThisType, ViewKind};
use collect::DefId;
use faults::Faultable;
use hir::{FunctionKind, Item, ItemKind};
use thir::{Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::Ident;
use vocab::InternalType;

use crate::{Checker, TypeFault, TypeFaultKind, body::Context};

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
    /// `This`, of a method of a trait
    pub(crate) after: Option<Ident>,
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
                    r#type: target,
                }))
            }
            ItemKind::Global(global) => Some(thir::Item::Global(self.global(item.def, global))),
            ItemKind::Enum(_) => self.unsupported("`enum`", item.span),
            ItemKind::Trait(declaration) => {
                self.trait_item(declaration, item.span);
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
        self.with_parameters(scope, |checker| {
            checker.function_body(def, function.body, &signature);
            let parameters = function
                .parameters
                .iter()
                .zip(&*signature.parameters)
                .map(|(declared, typed)| (declared.default, typed.r#type));
            checker.default_values(def, signature.receiver, Defaults::Parameters, parameters);
        });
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
            expected: Some(signature.return_type),
        };
        let (body, _) = self.check_body(source, context);
        self.thir.insert_body(def, body);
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
            let context = Context {
                def,
                receiver,
                this: None,
                // a default of a parameter sees those before it; a field has none
                parameters: match of {
                    Defaults::Parameters => values[..position]
                        .iter()
                        .map(|(_, r#type)| *r#type)
                        .collect(),
                    Defaults::Fields => Vec::new(),
                },
                expected: Some(expected),
            };
            let (body, _) = self.check_body(source, context);
            self.thir.insert_default(def, position, body);
        }
    }

    /// The type of a constant: the written one, or that of its value.
    fn global(&mut self, def: DefId, global: &hir::Global) -> TypeId {
        let written = global
            .r#type
            .as_ref()
            .filter(|written| written.kind != hir::TypeKind::Infer)
            .map(|written| self.lower_type(written, None));
        let Some(source) = self.body_of(global.value) else {
            return written.unwrap_or(TypeId::ERROR);
        };
        let context = Context {
            def,
            receiver: None,
            this: None,
            parameters: Vec::new(),
            expected: written,
        };
        let (body, value) = self.check_body(source, context);
        self.thir.insert_body(def, body);
        written.unwrap_or(value)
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
        if function.constness == Constness::Const {
            return self.unsupported("a `const` function", span);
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
            (FunctionKind::Normal, Some(member)) => (Some(member.receiver), None),
            (FunctionKind::Normal, None) => (None, None),
            (FunctionKind::Method { r#type, this }, None) => {
                let receiver = self.lower_type(r#type, None);
                let this = self.this_parameter(this.ty, receiver);
                (Some(receiver), this)
            }
        };
        let generics = match &member {
            Some(member) => Arr::from_vec(
                member
                    .before
                    .iter()
                    .chain(&*generics)
                    .chain(&member.after)
                    .cloned()
                    .collect(),
            ),
            None => generics,
        };
        let parameters = function
            .parameters
            .iter()
            .map(|parameter| thir::Parameter {
                name: parameter.name.clone(),
                mutable: parameter.mutable,
                r#type: self.lower_type(&parameter.r#type, receiver),
            })
            .collect::<Vec<_>>();
        let return_type = self.lower_type(&function.return_type, receiver);
        if function.foreign.is_some() {
            for (written, parameter) in function.parameters.iter().zip(&parameters) {
                self.c_compatible(parameter.r#type, written.r#type.span);
            }
            self.c_compatible(return_type, function.return_type.span);
        }

        Some(thir::Signature {
            name: function.name.clone(),
            generics,
            receiver,
            this,
            parameters: Arr::from_vec(parameters),
            return_type,
            foreign: function.foreign.clone(),
        })
    }

    /// The names of the type parameters of an item, when all of them can be typed.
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
                .find(|bound| !self.is_maybe_sized(bound))
            {
                return self.unsupported("a bound on a type parameter", bound.span);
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

    pub(crate) fn structure(
        &mut self,
        declaration: &hir::Struct,
        span: Span,
    ) -> Option<thir::Struct> {
        let generics = self.type_parameters(&declaration.generics, span)?;
        if declaration.semantics == Semantics::Shared {
            return self.unsupported("`shared struct`", span);
        }
        if declaration.view == ViewKind::View {
            return self.unsupported("a view struct", span);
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
            Type::Primitive(_) | Type::RawPointer(_) | Type::Error => return,
            Type::Named { def, .. } if self.language.c_types.contains_key(def) => return,
            _ => None,
        };
        if let Some((r#type, suggested)) = kind {
            let kind = TypeFaultKind::NotCType { r#type, suggested };
            self.faults.push(TypeFault::new_error(kind, span));
            return;
        }
        if self.owns_memory(r#type) {
            let fault = TypeFault::new_error(TypeFaultKind::NotFfiSafe, span);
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
            Type::Named { def, .. } if Some(def) == self.language.str => true,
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
