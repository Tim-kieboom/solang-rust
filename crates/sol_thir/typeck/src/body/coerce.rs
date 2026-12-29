//! The conversions that are not written: a reference becomes a reference to a trait object where the
//! expected type names it (GRAMMAR 5.18), and a reference to an array a slice (5.15).

use crate::TypeFaultKind;
use thir::{ExpressionKind, Type, TypeId};
use utils::{collections::array::Arr, span::Span};

use super::{Asker, BodyChecker};
use crate::infer::Variable;

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The node `value`, of the type `variable`, where `expected` is wanted: itself, or made an object of.
    /// A fault is reported when it can be neither.
    pub(super) fn coerce_value(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        expected: Variable,
        asker: Asker,
        span: Span,
    ) -> thir::ExpressionId {
        if let Some(object) = self.object(value, variable, expected, span) {
            return object;
        }
        if let Some(slice) = self.array_as_slice(value, variable, expected, span) {
            return slice;
        }
        let span = self.blamed(value, span);
        let faults = self.checker.faults.len();
        self.coerce(variable, expected, asker, span);
        if self.checker.faults.len() > faults {
            self.offer_borrow(value, span);
        }
        value
    }

    /// `value` as an object, when an object is expected and it is a reference to something else.
    fn object(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        expected: Variable,
        span: Span,
    ) -> Option<thir::ExpressionId> {
        let (mutable, wanted) = self
            .inference
            .reference(expected, self.checker.thir.types())?;
        let to = self.inference.known_type(wanted)?;
        let Type::Dyn {
            r#trait,
            associated,
        } = self.checker.thir.types().get(to)
        else {
            return None;
        };
        let (r#trait, associated) = (*r#trait, associated.clone());
        let (found, from) = self
            .inference
            .reference(variable, self.checker.thir.types())?;
        if found != mutable {
            return None;
        }
        let from = self.inference.decide(from, &mut self.checker.thir);
        if from == to || from == TypeId::ERROR {
            return None;
        }
        if !self.checker.unsizes(from, r#trait, &associated) {
            let name = self.checker.name_of(r#trait);
            let r#type = self.type_name(from).into();
            self.fault(TypeFaultKind::BoundNotMet { name, r#type }, span);
            return Some(value);
        }
        let methods = Arr::from_vec(self.checker.object_methods(r#trait));
        let span = self.body.expression(value).span;
        let kind = ExpressionKind::Unsize {
            operand: value,
            methods,
        };
        let r#type = self
            .checker
            .thir
            .intern(Type::Reference { mutable, inner: to });
        Some(self.typed(kind, span, r#type).0)
    }
}
