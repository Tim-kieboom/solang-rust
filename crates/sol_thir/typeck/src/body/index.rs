//! `a[i]` on `[dyn]T`: the element behind what the `index` method of the array gives, or `indexMut` where the
//! element is changed. Other types have it through `Index` and `IndexMut`, whose type argument is not typed yet.

use collect::DefId;
use thir::{ExpressionId, ExpressionKind, Type, TypeId};
use utils::span::Span;

use super::{BodyChecker, Typed};
use crate::infer::Variable;

/// An `a[i]` that reads, until something turns out to change the element.
pub(super) struct Indexed {
    /// the array, behind every reference, and its type
    target: ExpressionId,
    base: TypeId,
    argument: hir::Argument,
    value: Typed,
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
        let (target, base) = self.dereferenced(target, variable);
        if base == TypeId::ERROR {
            return self.error_node(span);
        }
        let Some(method) = self.array_method(base, "index") else {
            self.unsupported("indexing a type other than `[dyn]T`", span);
            return self.error_node(span);
        };
        let indexed = Indexed {
            target,
            base,
            argument: hir::Argument {
                name: None,
                value: index,
            },
            value,
        };
        let Some((call, element)) = self.element(method, &indexed, span) else {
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
                self.make_mutable(indexed.target);
                if !self.is_mutable_place(indexed.target) {
                    return;
                }
                let span = self.body.expression(place).span;
                if let Some(method) = self.array_method(indexed.base, "indexMut")
                    && let Some((call, _)) = self.element(method, &indexed, span)
                {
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

    /// The call of `method` for `indexed`, and the type of the element that its result refers to.
    fn element(
        &mut self,
        method: DefId,
        indexed: &Indexed,
        span: Span,
    ) -> Option<(ExpressionId, Variable)> {
        let (call, reference) = self.call_method(
            method,
            (indexed.target, indexed.base),
            &[],
            (std::slice::from_ref(&indexed.argument), &[indexed.value]),
            span,
        );
        let (_, element) = self
            .inference
            .reference(reference, self.checker.thir.types())?;
        Some((call, element))
    }
}
