//! Which expressions can be written to.

use ast::Mutable;
use thir::{ExpressionKind, Type, TypeId};
use utils::span::Span;

use super::{BodyChecker, Typed};
use crate::TypeFaultKind;

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// Whether `place` may be changed: a `mut` local or `this`, a field of one, or what a `&mut` points
    /// to. A value that is in no variable may be changed too.
    pub(super) fn is_mutable_place(&self, place: thir::ExpressionId) -> bool {
        match &self.body.expression(place).kind {
            ExpressionKind::Local(local) => self.body.local(*local).mutable.is_mut(),
            ExpressionKind::This => self.this.as_ref().is_some_and(|this| this.mutable.is_mut()),
            ExpressionKind::Field { target, .. } => self.is_mutable_place(*target),
            ExpressionKind::Dereference(operand) => {
                let r#type = self.body.expression(*operand).r#type;
                !matches!(
                    self.checker.thir.types().get(r#type),
                    Type::Reference { mutable, .. } if !mutable.is_mut()
                )
            }
            _ => true,
        }
    }

    /// `&operand` and `&mut operand`. The type of the operand is decided here: a number that is borrowed is
    /// an `int` or `f64` unless something said otherwise before.
    pub(super) fn address_of(
        &mut self,
        mutable: Mutable,
        operand: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let (operand, variable) = self.expression(operand);
        let inner = self.inference.decide(variable, &mut self.checker.thir);
        if inner == TypeId::ERROR {
            return self.error_node(span);
        }
        if mutable.is_mut() && !self.is_mutable_place(operand) {
            self.unsupported("`&mut` of a place that is not `mut`", span);
        }
        let r#type = self.checker.thir.intern(Type::Reference { mutable, inner });
        self.typed(ExpressionKind::Reference { mutable, operand }, span, r#type)
    }

    /// `*operand`, of a reference. `Deref` of other types needs traits.
    pub(super) fn dereference(&mut self, operand: hir::ExpressionId, span: Span) -> Typed {
        let (operand, variable) = self.expression(operand);
        let r#type = self.inference.decide(variable, &mut self.checker.thir);
        match *self.checker.thir.types().get(r#type) {
            Type::Reference { inner, .. } => {
                self.typed(ExpressionKind::Dereference(operand), span, inner)
            }
            Type::Error => self.error_node(span),
            _ => self.not_yet("a dereference of this type", span),
        }
    }

    /// The left of an assignment. GRAMMAR has no fault name for a place that is not `mut` (docs/TODO.md).
    pub(super) fn assignable(&mut self, place: thir::ExpressionId, span: Span) {
        if !self.is_mutable_place(place) {
            self.unsupported("assigning to a place that is not `mut`", span);
        }
        self.assignable_field(place, span);
    }

    /// Another package may only assign a field that says so (GRAMMAR 2.6).
    fn assignable_field(&mut self, place: thir::ExpressionId, span: Span) {
        let ExpressionKind::Field {
            target,
            index,
            name,
        } = &self.body.expression(place).kind
        else {
            return;
        };
        let target = self.body.expression(*target).r#type;
        let Type::Named(r#struct) = *self.checker.thir.types().get(target) else {
            return;
        };
        let Some(declared) = self.checker.declared_struct(r#struct) else {
            return;
        };
        let write_visibility = declared.fields[*index].write_visibility;
        if !self.checker.assigns(self.def, r#struct, write_visibility) {
            let name = name.as_str().into();
            self.fault(TypeFaultKind::AssignToPrivateField { name }, span);
        }
    }
}
