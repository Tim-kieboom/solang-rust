//! The built in operators and the checks that panic (GRAMMAR 5.15): overflow, division by zero and a shift
//! by the width or more. These are the checks of a debug build.

use ast::{BinaryOperatorKind, UnaryOperatorKind};
use mir::{AssertKind, Constant, ConstantKind, Operand, Place, Rvalue, TerminatorKind, Unwind};
use thir::{ExpressionId, ExpressionKind, Thir, Type, TypeId};
use utils::span::Span;
use vocab::{InternalType, Literal, NumberValue, SuffixedNumber};

use crate::body::{Builder, Lowered, Stop};

/// What the operand of an operator is, for the checks it needs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Numeric {
    Signed,
    Unsigned,
    Other,
}

impl Builder<'_> {
    pub(crate) fn unary(
        &mut self,
        operator: UnaryOperatorKind,
        operand: ExpressionId,
        r#type: TypeId,
        span: Span,
    ) -> Lowered<Rvalue> {
        if let Some(constant) = negated(self.thir, self.source, operator, operand, r#type) {
            return Ok(Rvalue::Use(Operand::Constant(constant)));
        }
        let operand = self.operand(operand)?;
        if operator == UnaryOperatorKind::Negative && self.numeric(r#type) == Numeric::Signed {
            let overflows = Rvalue::NegationOverflows(operand.clone());
            self.check(overflows, false, AssertKind::Overflow, span);
        }
        Ok(Rvalue::Unary { operator, operand })
    }

    /// The constant that `id` is, when it is a `-` before a number.
    pub(crate) fn negated_literal(&mut self, id: ExpressionId) -> Option<Constant> {
        let expression = self.source.expression(id);
        match expression.kind {
            ExpressionKind::Unary {
                operator, operand, ..
            } => negated(self.thir, self.source, operator, operand, expression.r#type),
            _ => None,
        }
    }

    pub(crate) fn binary(
        &mut self,
        operator: BinaryOperatorKind,
        left: ExpressionId,
        right: ExpressionId,
        span: Span,
    ) -> Lowered<Rvalue> {
        let r#type = self.source.expression(left).r#type;
        let mut operands = self.operands(&[left, right])?.into_iter();
        let (Some(left), Some(right)) = (operands.next(), operands.next()) else {
            return Err(Stop::Unsupported);
        };
        self.checked_binary(operator, left, right, r#type, span)
    }

    /// `left operator right` on operands of `r#type`, after the checks it needs.
    pub(crate) fn checked_binary(
        &mut self,
        operator: BinaryOperatorKind,
        left: Operand,
        right: Operand,
        r#type: TypeId,
        span: Span,
    ) -> Lowered<Rvalue> {
        use BinaryOperatorKind as Operator;

        let numeric = self.numeric(r#type);
        match operator {
            Operator::Add | Operator::Sub | Operator::Mul | Operator::Pow => {
                if numeric != Numeric::Other {
                    self.check_overflow(operator, &left, &right, AssertKind::Overflow, span);
                }
            }
            Operator::Div | Operator::Rem => {
                if numeric != Numeric::Other {
                    self.check_divisor(&right, r#type, span);
                }
                // `MIN / -1`, an `Overflow` that a release build keeps (GRAMMAR 5.15)
                if numeric == Numeric::Signed {
                    self.check_overflow(operator, &left, &right, AssertKind::Overflow, span);
                }
            }
            Operator::ShiftLeft | Operator::ShiftRight => {
                self.check_overflow(operator, &left, &right, AssertKind::ShiftOverflow, span);
            }
            Operator::And
            | Operator::Or
            | Operator::Xor
            | Operator::Eq
            | Operator::NotEq
            | Operator::Lesser
            | Operator::Greater
            | Operator::LesserEQ
            | Operator::GreaterEq => {}
            // the short circuits are control flow (`flow`); ranges and the operators of GRAMMAR 12 are
            // not built
            _ => return Err(Stop::Unsupported),
        }
        Ok(Rvalue::Binary {
            operator,
            left,
            right,
        })
    }

    fn check_overflow(
        &mut self,
        operator: BinaryOperatorKind,
        left: &Operand,
        right: &Operand,
        kind: AssertKind,
        span: Span,
    ) {
        let overflows = Rvalue::Overflows {
            operator,
            left: left.clone(),
            right: right.clone(),
        };
        self.check(overflows, false, kind, span);
    }

    fn check_divisor(&mut self, divisor: &Operand, r#type: TypeId, span: Span) {
        let zero = self.literal(Literal::Int(0), r#type);
        let is_zero = Rvalue::Binary {
            operator: BinaryOperatorKind::Eq,
            left: divisor.clone(),
            right: zero,
        };
        self.check(is_zero, false, AssertKind::DivideByZero, span);
    }

    /// Panics unless `condition` is `expected`.
    fn check(&mut self, condition: Rvalue, expected: bool, kind: AssertKind, span: Span) {
        let bool = self.mir.intern(Type::Primitive(InternalType::Bool));
        let result = Place::local(self.temporary(bool, span));
        self.assign(result.clone(), condition, span);
        let next = self.body.alloc_block();
        self.terminate(
            TerminatorKind::Assert {
                condition: Operand::Copy(result),
                expected,
                kind,
                target: next,
                unwind: Unwind::Continue,
            },
            span,
        );
        self.block = next;
    }

    fn numeric(&self, r#type: TypeId) -> Numeric {
        use InternalType as Int;

        match self.thir.types().get(r#type) {
            Type::Primitive(Int::Int | Int::I8 | Int::I16 | Int::I32 | Int::I64 | Int::I128) => {
                Numeric::Signed
            }
            Type::Primitive(Int::Uint | Int::U8 | Int::U16 | Int::U32 | Int::U64 | Int::U128) => {
                Numeric::Unsigned
            }
            _ => Numeric::Other,
        }
    }
}

/// The constant that `operator operand` is, when it is a `-` before a number of `source`. `-128i8` is a
/// value of its type, though `128i8` is not, so a negated number is one constant.
pub(crate) fn negated(
    thir: &Thir,
    source: &thir::Body,
    operator: UnaryOperatorKind,
    operand: ExpressionId,
    r#type: TypeId,
) -> Option<Constant> {
    if operator != UnaryOperatorKind::Negative {
        return None;
    }
    let ExpressionKind::Literal(literal) = &source.expression(operand).kind else {
        return None;
    };
    let Type::Primitive(suffix) = *thir.types().get(r#type) else {
        return None;
    };
    let value = match literal {
        Literal::Int(value) => NumberValue::Int(-i128::from(*value)),
        Literal::Uint(value) => NumberValue::Int(0i128.checked_sub_unsigned(*value)?),
        Literal::Float(value) => NumberValue::Float(-value),
        _ => return None,
    };
    let literal = Literal::Suffixed(SuffixedNumber { value, suffix });
    Some(Constant {
        kind: ConstantKind::Literal(literal),
        r#type,
    })
}
