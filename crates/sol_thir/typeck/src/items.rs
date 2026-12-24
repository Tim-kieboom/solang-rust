//! The type of each item of the crate that is checked.

use ast::{Constness, Semantics, ThisType, ViewKind};
use collect::DefId;
use hir::{FunctionKind, Item, ItemKind};
use thir::{Type, TypeId};
use utils::{collections::array::Arr, span::Span};

use crate::{Checker, body::Context};

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The type of `item`, or `None` for an item that has none or that cannot be typed.
    pub(crate) fn item_type(&mut self, item: &Item) -> Option<thir::Item> {
        match &item.kind {
            ItemKind::Function(function) => {
                let signature = self.signature_of(item.def)?;
                self.function_body(item.def, function.body, &signature);
                let parameters = function
                    .parameters
                    .iter()
                    .zip(&*signature.parameters)
                    .map(|(declared, typed)| (declared.default, typed.r#type));
                self.default_values(item.def, signature.receiver, parameters);
                Some(thir::Item::Function(signature))
            }
            ItemKind::Struct(declaration) => {
                let structure = self.structure_of(item.def)?;
                let fields = declaration
                    .fields
                    .iter()
                    .zip(&*structure.fields)
                    .map(|(declared, typed)| (declared.default, typed.r#type));
                self.default_values(item.def, None, fields);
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
            ItemKind::Trait(_) => self.unsupported("`trait`", item.span),
            ItemKind::Implementation(_) => self.unsupported("`impl`", item.span),
            ItemKind::Error => None,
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
        values: impl Iterator<Item = (Option<hir::BodyId>, TypeId)>,
    ) {
        for (position, (default, expected)) in values.enumerate() {
            let Some(source) = default.and_then(|default| self.body_of(default)) else {
                continue;
            };
            let context = Context {
                def,
                receiver,
                this: None,
                parameters: Vec::new(),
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
    ) -> Option<thir::Signature> {
        if function.asyncness.is_async() {
            return self.unsupported("`async`", span);
        }
        if function.constness == Constness::Const {
            return self.unsupported("a `const` function", span);
        }
        if !function.generics.parameters.is_empty() {
            return self.unsupported("a generic function", span);
        }
        if !function.contracts.is_empty() {
            return self.unsupported("a contract", span);
        }

        let (receiver, this) = match &function.kind {
            FunctionKind::Normal => (None, None),
            FunctionKind::Method { r#type, this } => {
                let receiver = self.lower_type(r#type, None);
                let this = self.this_parameter(this.ty, receiver);
                (Some(receiver), this)
            }
            FunctionKind::Cast { .. } => return self.unsupported("a cast function", span),
        };
        let parameters = function
            .parameters
            .iter()
            .map(|parameter| thir::Parameter {
                name: parameter.name.clone(),
                mutable: parameter.mutable,
                r#type: self.lower_type(&parameter.r#type, receiver),
            })
            .collect();
        let return_type = self.lower_type(&function.return_type, receiver);

        Some(thir::Signature {
            name: function.name.clone(),
            receiver,
            this,
            parameters: Arr::from_vec(parameters),
            return_type,
        })
    }

    pub(crate) fn structure(
        &mut self,
        declaration: &hir::Struct,
        span: Span,
    ) -> Option<thir::Struct> {
        if !declaration.generics.parameters.is_empty() {
            return self.unsupported("a generic struct", span);
        }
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
            fields: Arr::from_vec(fields),
        })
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
