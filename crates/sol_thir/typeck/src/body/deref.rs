//! `*x`, fields and methods through a type that implements `Deref` (GRAMMAR 5.15): a call of its `deref`, and of
//! its `derefMut` where what is reached is changed.

use thir::{ExpressionKind, TypeId};
use utils::span::Span;

use super::{BodyChecker, Typed};

/// A value reached through `deref`: what it was called on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Dereffed {
    target: thir::ExpressionId,
    base: TypeId,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// What `target`, of type `base`, dereferences to; `None` when `base` has no `Deref`.
    pub(super) fn user_deref(
        &mut self,
        target: thir::ExpressionId,
        base: TypeId,
        span: Span,
    ) -> Option<Typed> {
        let place = self.dereffed_by("deref", self.checker.language.deref, target, base, span)?;
        self.derefs.insert(place.0, Dereffed { target, base });
        Some(place)
    }

    /// Makes `place`, which `deref` reached, one that `derefMut` reaches, where what it is reached through may
    /// be changed. Says whether `place` is such a value.
    pub(super) fn make_deref_mutable(&mut self, place: thir::ExpressionId) -> bool {
        let Some(Dereffed { target, base }) = self.derefs.remove(&place) else {
            return false;
        };
        self.make_mutable(target);
        if !self.is_mutable_place(target) {
            return true;
        }
        let trait_mut = self.checker.language.deref_mut;
        let span = self.body.expression(place).span;
        if let Some((changed, _)) = self.dereffed_by("derefMut", trait_mut, target, base, span)
            && let ExpressionKind::Dereference(call) = self.body.expression(changed).kind
        {
            self.body.set_dereferenced(place, call);
        }
        true
    }

    /// The place that the method `name` of `r#trait` gives a reference to.
    fn dereffed_by(
        &mut self,
        name: &str,
        r#trait: Option<collect::DefId>,
        target: thir::ExpressionId,
        base: TypeId,
        span: Span,
    ) -> Option<Typed> {
        if !self.checker.satisfies(base, r#trait?) {
            return None;
        }
        let method = *self
            .checker
            .trait_methods(self.def, span, base, name)
            .first()?;
        let (call, reference) =
            self.call_method(method, (target, base), &[], (&[], Some(&[])), span);
        let (_, inner) = self
            .inference
            .reference(reference, self.checker.thir.types())?;
        Some(self.node(ExpressionKind::Dereference(call), span, inner))
    }
}
