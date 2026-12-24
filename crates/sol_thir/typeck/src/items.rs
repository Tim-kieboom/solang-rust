//! The type of each item of the crate that is checked.

use ast::{Constness, Semantics, ThisType, ViewKind};
use collect::DefId;
use hir::{FunctionKind, Item, ItemKind};
use thir::{Type, TypeId};
use utils::{collections::array::Arr, span::Span};

use crate::Checker;

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The type of `item`, or `None` for an item that has none or that cannot be typed.
    pub(crate) fn item_type(&mut self, item: &Item) -> Option<thir::Item> {
        match &item.kind {
            ItemKind::Function(function) => self
                .signature(function, item.span)
                .map(thir::Item::Function),
            ItemKind::Struct(declaration) => self
                .structure(declaration, item.span)
                .map(thir::Item::Struct),
            ItemKind::Alias(alias) => {
                let target = self.alias_target(item.def, item.span);
                Some(thir::Item::Alias(thir::Alias {
                    alias: alias.alias,
                    r#type: target,
                }))
            }
            ItemKind::Global(global) => match &global.r#type {
                Some(written) => Some(thir::Item::Global(self.lower_type(written, None))),
                None => self.unsupported("a constant without a written type", item.span),
            },
            ItemKind::Enum(_) => self.unsupported("`enum`", item.span),
            ItemKind::Trait(_) => self.unsupported("`trait`", item.span),
            ItemKind::Implementation(_) => self.unsupported("`impl`", item.span),
            ItemKind::Error => None,
        }
    }

    fn signature(&mut self, function: &hir::Function, span: Span) -> Option<thir::Signature> {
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

    fn structure(&mut self, declaration: &hir::Struct, span: Span) -> Option<thir::Struct> {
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
