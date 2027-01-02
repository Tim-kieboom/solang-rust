//! Which expressions can be written to.

use ast::Mutable;
use collect::DefId;
use thir::{ExpressionKind, Type, TypeId};
use utils::span::Span;

use super::{BodyChecker, Typed};
use crate::{
    TypeFaultKind,
    infer::{Shape, Variable, View},
};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// Whether `place` may be changed: a `mut` local or `this`, a field of one, or what a `&mut` points
    /// to. A value that is in no variable may be changed too.
    pub(super) fn is_mutable_place(&self, place: thir::ExpressionId) -> bool {
        // a captured variable is changed where the variable itself may be
        if let Some(mutable) = self.captured_places.get(&place) {
            return mutable.is_mut();
        }
        match &self.body.expression(place).kind {
            ExpressionKind::Local(local) => self.body.local(*local).mutable.is_mut(),
            ExpressionKind::This => self.this.as_ref().is_some_and(|this| this.mutable.is_mut()),
            ExpressionKind::Field { target, .. } => self.is_mutable_place(*target),
            ExpressionKind::Dereference(operand) if self.owned.contains(&place) => {
                self.is_mutable_place(*operand)
            }
            ExpressionKind::Dereference(operand) => {
                // asked of its variable: what it points at may not be decided yet
                let variable = self
                    .expression_types
                    .iter()
                    .rev()
                    .find_map(|(id, variable)| (id == operand).then_some(*variable));
                let types = self.checker.thir.types();
                variable
                    .and_then(|variable| self.inference.mutability(variable, types))
                    .is_none_or(|mutable| mutable.is_mut())
            }
            _ => true,
        }
    }

    /// `&operand` and `&mut operand`. A number that is borrowed stays as undecided as it was.
    pub(super) fn address_of(
        &mut self,
        mutable: Mutable,
        operand: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let (operand, variable) = self.expression(operand);
        if self.inference.is_error(variable) {
            return self.error_node(span);
        }
        if mutable.is_mut() {
            self.make_mutable(operand);
        }
        if mutable.is_mut() && !self.is_mutable_place(operand) {
            self.immutable(operand);
        }
        let reference = self
            .inference
            .structure(Shape::Reference(mutable), vec![variable]);
        self.node(
            ExpressionKind::Reference { mutable, operand },
            span,
            reference,
        )
    }

    /// `*operand`, of a reference, of a `*T` or of a type that implements `Deref`.
    pub(super) fn dereference(&mut self, operand: hir::ExpressionId, span: Span) -> Typed {
        let (operand, variable) = self.expression(operand);
        let reference = self
            .inference
            .reference(variable, self.checker.thir.types());
        if let Some((_, inner)) = reference {
            return self.node(ExpressionKind::Dereference(operand), span, inner);
        }
        // what a `*T` points at is the box's own, as a field is of its struct
        if let Some(inner) = self.inference.pointee(variable, self.checker.thir.types())
            && !self.is_unsized(inner)
        {
            let place = self.node(ExpressionKind::Dereference(operand), span, inner);
            self.owned.insert(place.0);
            return place;
        }
        let base = self.inference.decide(variable, &mut self.checker.thir);
        if base == TypeId::ERROR {
            return self.error_node(span);
        }
        match self.user_deref(operand, base, span) {
            Some(place) => place,
            None => self.not_yet("a dereference of this type", span),
        }
    }

    /// Whether `variable` is a `[..]T` or a `dyn`, which have no size: such a value cannot stand by itself.
    fn is_unsized(&mut self, variable: Variable) -> bool {
        if self.is_unsized_array(variable) {
            return true;
        }
        match self.inference.view(variable) {
            View::Known(r#type) => {
                matches!(self.checker.thir.types().get(r#type), Type::Dyn { .. })
            }
            View::Holds(shape, _) => matches!(shape, Shape::Dyn(..)),
            _ => false,
        }
    }

    /// The left of an assignment.
    pub(super) fn assignable(&mut self, place: thir::ExpressionId, span: Span) {
        if let Some(def) = self.constant_of(place) {
            let name = self.checker.name_of(def);
            let at = self.body.expression(place).span;
            self.fault(TypeFaultKind::AssignToConst { name }, at);
            return;
        }
        self.make_mutable(place);
        if !self.is_mutable_place(place) {
            self.immutable(place);
        }
        self.assignable_field(place, span);
    }

    /// The constant that `place` is, or is a part of.
    fn constant_of(&self, place: thir::ExpressionId) -> Option<DefId> {
        match &self.body.expression(place).kind {
            ExpressionKind::Constant(def) => Some(*def),
            ExpressionKind::Field { target, .. } => self.constant_of(*target),
            _ => None,
        }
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
        let Type::Named { def: r#struct, .. } = *self.checker.thir.types().get(target) else {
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
