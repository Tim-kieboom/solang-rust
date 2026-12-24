//! `T.(x)` between numbers (GRAMMAR 5.15 and 5.21). Only the lossless casts are typed.

use thir::{ExpressionKind, Type, TypeId};
use utils::span::Span;
use vocab::{Literal, Numeric};

use super::{BodyChecker, Typed};
use crate::{
    TypeFaultKind,
    infer::{Variable, is_float, is_integer},
};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn cast(
        &mut self,
        written: &hir::Type,
        value: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let this = self.this.as_ref().map(|this| this.r#type);
        let target = self.checker.lower_type(written, this);
        let typed = self.expression(value);
        let (operand, variable) = self.operand(typed);
        if target == TypeId::ERROR {
            return self.error_node(span);
        }
        let Some(numeric) = self.numeric(target) else {
            return self.not_yet("this cast", span);
        };
        if self.takes_type_of(value, numeric) {
            let expected = self.inference.known(target);
            self.coerce(variable, expected, span);
        }
        self.casts.push((variable, target, span));
        let result = self.inference.known(target);
        self.node(ExpressionKind::Cast(operand), span, result)
    }

    /// Whether `value` is a number without a suffix, maybe negated, that can be written as a `target`.
    fn takes_type_of(&self, value: hir::ExpressionId, target: Numeric) -> bool {
        match &self.source.expression(value).kind {
            hir::ExpressionKind::Literal(Literal::Int(_) | Literal::Uint(_)) => match target {
                Numeric::C(_) => true,
                Numeric::Primitive(primitive) => is_integer(primitive),
            },
            hir::ExpressionKind::Literal(Literal::Float(_)) => {
                matches!(target, Numeric::Primitive(primitive) if is_float(primitive))
            }
            hir::ExpressionKind::Unary {
                operator: ast::UnaryOperatorKind::Negative,
                operand,
            } => self.takes_type_of(*operand, target),
            _ => false,
        }
    }

    fn numeric(&self, r#type: TypeId) -> Option<Numeric> {
        match self.checker.thir.types().get(r#type) {
            Type::Primitive(primitive) if is_integer(*primitive) || is_float(*primitive) => {
                Some(Numeric::Primitive(*primitive))
            }
            Type::Named(def) => self
                .checker
                .language
                .c_types
                .get(def)
                .copied()
                .map(Numeric::C),
            _ => None,
        }
    }

    pub(super) fn check_cast(&mut self, from: Variable, to: TypeId, span: Span) {
        let from = self.inference.finish(from, &mut self.checker.thir);
        if from == TypeId::ERROR || from == to {
            return;
        }
        let (Some(source), Some(target)) = (self.numeric(from), self.numeric(to)) else {
            self.unsupported("this cast", span);
            return;
        };
        // `std.ffi` casts its types to and from the integers only (GRAMMAR 5.21)
        let c_to_c_or_float = match (source, target) {
            (Numeric::C(_), Numeric::C(_)) => true,
            (Numeric::C(_), Numeric::Primitive(other))
            | (Numeric::Primitive(other), Numeric::C(_)) => is_float(other),
            (Numeric::Primitive(_), Numeric::Primitive(_)) => false,
        };
        if c_to_c_or_float {
            self.unsupported("this cast", span);
        } else if !source.converts_losslessly(target) {
            let kind = TypeFaultKind::LossyCast {
                from: name(source),
                to: name(target),
            };
            self.fault(kind, span);
        }
    }
}

fn name(numeric: Numeric) -> Box<str> {
    match numeric {
        Numeric::Primitive(primitive) => primitive.as_str().into(),
        Numeric::C(c_type) => c_type.name().into(),
    }
}
