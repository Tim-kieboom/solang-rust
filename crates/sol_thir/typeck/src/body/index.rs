//! `a[i]` on `[dyn]T` and on a slice: the element behind what the `index` method of the array gives, or
//! `indexMut` where the element is changed, and for a slice the functions of `std` that do the same. Other types have it through `Index` and `IndexMut`, whose type argument is not typed yet.

use ast::Mutable;
use collect::DefId;
use thir::{ExpressionId, ExpressionKind, Type, TypeId};
use utils::span::Span;

use super::{BodyChecker, Typed};
use crate::infer::Variable;

/// An `a[i]` that reads, until something turns out to change the element.
pub(super) struct Indexed {
    /// the array, behind every reference, and its type; or the slice
    target: ExpressionId,
    of: Of,
    argument: hir::Argument,
    value: Typed,
}

#[derive(Clone, Copy)]
enum Of {
    Array(TypeId),
    /// with the type of the slice, and whether it may be written through
    Slice(Variable, Mutable),
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn index(
        &mut self,
        target: hir::ExpressionId,
        index: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let (target, variable) = self.expression(target);
        let value = self.expression(index);
        let (target, of) = match self.as_slice(target, variable) {
            Some(((target, variable), mutable)) => (target, Of::Slice(variable, mutable)),
            None => {
                let (target, base) = self.dereferenced(target, variable);
                if base == TypeId::ERROR {
                    return self.error_node(span);
                }
                (target, Of::Array(base))
            }
        };
        let indexed = Indexed {
            target,
            of,
            argument: hir::Argument {
                name: None,
                value: index,
            },
            value,
        };
        let Some((call, element)) = self.element(&indexed, false, span) else {
            return self.error_node(span);
        };
        let (place, element) = self.node(ExpressionKind::Dereference(call), span, element);
        self.indexed.insert(place, indexed);
        (place, element)
    }

    /// Makes each `a[i]` that `place` is part of a call of `indexMut`, where the array itself may be changed.
    pub(super) fn make_mutable(&mut self, place: ExpressionId) {
        match self.body.expression(place).kind {
            ExpressionKind::Field { target, .. } => self.make_mutable(target),
            ExpressionKind::Dereference(_) => {
                let Some(indexed) = self.indexed.remove(&place) else {
                    return;
                };
                let changeable = match indexed.of {
                    Of::Array(_) => {
                        self.make_mutable(indexed.target);
                        self.is_mutable_place(indexed.target)
                    }
                    // what a slice refers to is changed through it, wherever it is kept
                    Of::Slice(_, mutable) => mutable.is_mut(),
                };
                if !changeable {
                    return;
                }
                let span = self.body.expression(place).span;
                if let Some((call, _)) = self.element(&indexed, true, span) {
                    self.body.set_dereferenced(place, call);
                }
            }
            _ => (),
        }
    }

    pub(super) fn array_method(&mut self, base: TypeId, name: &str) -> Option<DefId> {
        match self.checker.thir.types().get(base) {
            Type::Named { def, .. } if Some(*def) == self.checker.language.dyn_array => {
                self.checker.method(base, name).flatten()
            }
            _ => None,
        }
    }

    /// The call that gives a reference to the element `indexed`, `&mut` where it is `changed`, and the type
    /// of the element.
    fn element(
        &mut self,
        indexed: &Indexed,
        changed: bool,
        span: Span,
    ) -> Option<(ExpressionId, Variable)> {
        let (call, reference) = match indexed.of {
            Of::Array(base) => {
                let name = if changed { "indexMut" } else { "index" };
                let Some(method) = self.array_method(base, name) else {
                    self.unsupported("indexing anything but a `[dyn]T` or a slice", span);
                    return None;
                };
                self.call_method(
                    method,
                    (indexed.target, base),
                    &[],
                    (std::slice::from_ref(&indexed.argument), &[indexed.value]),
                    span,
                )
            }
            Of::Slice(variable, mutable) => {
                let items = self.checker.language.slice?;
                let slice = (indexed.target, variable);
                let (function, slice) = if changed {
                    (items.index_mut, slice)
                } else {
                    (items.index, self.shared_slice(slice, mutable))
                };
                self.standard_call(function, &[slice, indexed.value], span)
            }
        };
        let (_, element) = self
            .inference
            .reference(reference, self.checker.thir.types())?;
        Some((call, element))
    }
}
