//! Limited types, `type Name := T limit range` (GRAMMAR 2.10).

use ast::{RangeKind, UnaryOperatorKind};
use hir::{Expression, ExpressionKind, Hir, ItemKind, Resolution};
use thir::{Type, TypeId};
use utils::span::Span;
use vocab::{InternalType, Literal};

use crate::{
    Checker, TypeFaultKind,
    checks::{maximum, minimum},
    infer::is_integer,
};

/// How many constants a bound may lead through before it counts as a cycle.
const DEPTH: u32 = 16;

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a Hir>,
{
    /// The type of a `base` with the limit that `range` writes.
    pub(crate) fn limited(&mut self, base: TypeId, range: hir::BodyId, span: Span) -> TypeId {
        let base = match self.thir.types().get(base) {
            Type::Primitive(it) if is_integer(*it) || *it == InternalType::Char => *it,
            Type::Error => return TypeId::ERROR,
            _ => {
                self.report(TypeFaultKind::LimitNeedsInteger, span);
                return TypeId::ERROR;
            }
        };
        let Some(body) = self.body_of(range) else {
            return TypeId::ERROR;
        };
        let value = body.expression(body.value());
        let ExpressionKind::Range { start, end, kind } = &value.kind else {
            return self.unsupported_type("this limit", value.span);
        };
        let (least, most) = self.base_range(base);
        let bound = |expression: Option<hir::ExpressionId>, open: i128| match expression {
            Some(it) => self.bound(body, body.expression(it), DEPTH),
            None => Some(open),
        };
        let (Some(low), Some(high)) = (bound(*start, least), bound(*end, most)) else {
            return self.unsupported_type("a bound that is not a literal or a constant", span);
        };
        let high = match (end, kind) {
            (Some(_), RangeKind::Exclusive) => high.saturating_sub(1),
            _ => high,
        };
        if low > high {
            self.report(TypeFaultKind::EmptyLimit, span);
            return TypeId::ERROR;
        }
        if low < least || high > most {
            let r#type = base.as_str().into();
            self.report(TypeFaultKind::LiteralOutOfRange { r#type }, span);
            return TypeId::ERROR;
        }
        self.thir.intern(Type::Limited { base, low, high })
    }

    /// The least and the greatest value of `base`; a `u128` stops at the greatest `i128`.
    fn base_range(&self, base: InternalType) -> (i128, i128) {
        if base == InternalType::Char {
            return (0, i128::from(u32::from(char::MAX)));
        }
        let fixed = self.target.fixed_width(base);
        let most = i128::try_from(maximum(fixed)).unwrap_or(i128::MAX);
        (minimum(fixed), most)
    }

    /// The number a bound is: a literal, one with a `-`, or a constant that is one.
    fn bound(&self, body: &hir::Body, expression: &Expression, depth: u32) -> Option<i128> {
        match &expression.kind {
            ExpressionKind::Literal(literal) => number(literal),
            ExpressionKind::Unary {
                operator: UnaryOperatorKind::Negative,
                operand,
            } => self
                .bound(body, body.expression(*operand), depth)?
                .checked_neg(),
            ExpressionKind::Path(path) if path.tail.is_empty() && depth > 0 => {
                let Resolution::Definition(def) = path.resolution else {
                    return None;
                };
                let value = match &self.item_of(def)?.kind {
                    ItemKind::Function(function) if self.is_constant(def) => function.body?,
                    ItemKind::Global(global) if global.mutable == ast::Mutable::Immut => {
                        global.value
                    }
                    _ => return None,
                };
                let body = self.body_of(value)?;
                self.bound(body, body.expression(body.value()), depth - 1)
            }
            _ => None,
        }
    }
}

fn number(literal: &Literal) -> Option<i128> {
    match literal {
        Literal::Int(value) => Some((*value).into()),
        Literal::Uint(value) => i128::try_from(*value).ok(),
        Literal::Char(value) => Some(u32::from(*value).into()),
        _ => None,
    }
}
