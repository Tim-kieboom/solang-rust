//! The built in operators on values (GRAMMAR 5.15, 5.33). A result wider than its type is cut off where it is
//! written; whether it fits is asked first, by [`overflows`].

use std::cmp::Ordering;

use ast::{BinaryOperatorKind, UnaryOperatorKind};
use vocab::InternalType;

use crate::{RunError, Value, machine::width};

pub(crate) fn unary(operator: UnaryOperatorKind, value: Value) -> Result<Value, RunError> {
    Ok(match (operator, value) {
        (UnaryOperatorKind::Negative, Value::Int(value)) => Value::Int(value.wrapping_neg()),
        (UnaryOperatorKind::Negative, Value::Float(value)) => Value::Float(-value),
        (UnaryOperatorKind::Not, Value::Bool(value)) => Value::Bool(!value),
        (UnaryOperatorKind::Not, Value::Int(value)) => Value::Int(!value),
        (UnaryOperatorKind::Not, Value::Uint(value)) => Value::Uint(!value),
        _ => return Err(RunError::NotSupported("this operator on this value")),
    })
}

/// `left operator right`, both of `kind` (a shift amount may be of another).
pub(crate) fn binary(
    operator: BinaryOperatorKind,
    left: Value,
    right: Value,
    kind: InternalType,
) -> Result<Value, RunError> {
    use BinaryOperatorKind as Operator;

    let ordering = || left_to_right(left, right);
    Ok(match operator {
        Operator::Eq => Value::Bool(ordering() == Some(Ordering::Equal)),
        Operator::NotEq => Value::Bool(ordering() != Some(Ordering::Equal)),
        Operator::Lesser => Value::Bool(ordering() == Some(Ordering::Less)),
        Operator::Greater => Value::Bool(ordering() == Some(Ordering::Greater)),
        Operator::LesserEQ => {
            Value::Bool(matches!(ordering(), Some(Ordering::Less | Ordering::Equal)))
        }
        Operator::GreaterEq => Value::Bool(matches!(
            ordering(),
            Some(Ordering::Greater | Ordering::Equal)
        )),
        _ => match (left, right) {
            (Value::Bool(left), Value::Bool(right)) => Value::Bool(match operator {
                Operator::And => left & right,
                Operator::Or => left | right,
                Operator::Xor => left ^ right,
                _ => return Err(RunError::NotSupported("this operator on `bool`")),
            }),
            (Value::Float(left), Value::Float(right)) => float(operator, left, right, kind)?,
            (Value::Int(left), right) => signed(operator, left, right, kind)?.1,
            (Value::Uint(left), right) => unsigned(operator, left, right, kind)?.1,
            _ => return Err(RunError::NotSupported("this operator on these values")),
        },
    })
}

/// Whether the result of `left operator right` is no value of `kind`, or the shift is too far.
pub(crate) fn overflows(
    operator: BinaryOperatorKind,
    left: Value,
    right: Value,
    kind: InternalType,
) -> Result<bool, RunError> {
    Ok(match left {
        Value::Int(left) => signed(operator, left, right, kind)?.0,
        Value::Uint(left) => unsigned(operator, left, right, kind)?.0,
        _ => return Err(RunError::NotSupported("overflow of this value")),
    })
}

/// Whether `-value` is no value of `kind`: only the smallest signed number.
pub(crate) fn negation_overflows(value: Value, kind: InternalType) -> bool {
    value == Value::Int(smallest(kind))
}

fn left_to_right(left: Value, right: Value) -> Option<Ordering> {
    match (left, right) {
        (Value::None, Value::None) => Some(Ordering::Equal),
        (Value::Bool(left), Value::Bool(right)) => Some(left.cmp(&right)),
        (Value::Char(left), Value::Char(right)) => Some(left.cmp(&right)),
        (Value::Int(left), Value::Int(right)) => Some(left.cmp(&right)),
        (Value::Uint(left), Value::Uint(right)) => Some(left.cmp(&right)),
        // `NaN` is unordered
        (Value::Float(left), Value::Float(right)) => left.partial_cmp(&right),
        _ => None,
    }
}

fn float(
    operator: BinaryOperatorKind,
    left: f64,
    right: f64,
    kind: InternalType,
) -> Result<Value, RunError> {
    use BinaryOperatorKind as Operator;

    macro_rules! compute {
        ($left:expr, $right:expr) => {
            match operator {
                Operator::Add => $left + $right,
                Operator::Sub => $left - $right,
                Operator::Mul => $left * $right,
                Operator::Div => $left / $right,
                Operator::Rem => $left % $right,
                Operator::Pow => $left.powf($right),
                _ => return Err(RunError::NotSupported("this operator on floats")),
            }
        };
    }
    Ok(Value::Float(if kind == InternalType::F32 {
        f64::from(compute!(left as f32, right as f32))
    } else {
        compute!(left, right)
    }))
}

fn smallest(kind: InternalType) -> i128 {
    i128::MIN >> (128 - width(kind))
}

/// How far a shift goes, when it stays inside the type.
fn distance(amount: Value, kind: InternalType) -> Option<u32> {
    let amount = match amount {
        Value::Int(amount) => u32::try_from(amount).ok()?,
        Value::Uint(amount) => u32::try_from(amount).ok()?,
        _ => return None,
    };
    ((amount as usize) < width(kind)).then_some(amount)
}

/// An exponent for `checked_pow`: a huge one keeps only whether it is even, which is all that `0`, `1` and
/// `-1` depend on; every other base overflows long before.
fn exponent(value: u128) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX - 1 + (value & 1) as u32)
}

/// Whether a signed operation overflows, and its result cut off.
fn signed(
    operator: BinaryOperatorKind,
    left: i128,
    right: Value,
    kind: InternalType,
) -> Result<(bool, Value), RunError> {
    use BinaryOperatorKind as Operator;

    if matches!(operator, Operator::ShiftLeft | Operator::ShiftRight) {
        let distance = distance(right, kind);
        let amount = distance.unwrap_or_default();
        let result = match operator {
            Operator::ShiftLeft => left.wrapping_shl(amount),
            _ => left.wrapping_shr(amount),
        };
        return Ok((distance.is_none(), Value::Int(result)));
    }
    let Value::Int(right) = right else {
        return Err(RunError::NotSupported("operands of two types"));
    };
    let (checked, wrapped) = match operator {
        Operator::Add => (left.checked_add(right), left.wrapping_add(right)),
        Operator::Sub => (left.checked_sub(right), left.wrapping_sub(right)),
        Operator::Mul => (left.checked_mul(right), left.wrapping_mul(right)),
        // a divisor of zero has its own check, before this one
        Operator::Div if right != 0 => (left.checked_div(right), left.wrapping_div(right)),
        // `MIN % -1` is `0`, but it panics like `MIN / -1`
        Operator::Rem if right != 0 => (
            (!(left == smallest(kind) && right == -1)).then(|| left.wrapping_rem(right)),
            left.wrapping_rem(right),
        ),
        Operator::Pow => {
            let Ok(right) = u128::try_from(right) else {
                return Err(RunError::NotSupported("a negative exponent"));
            };
            let right = exponent(right);
            (left.checked_pow(right), left.wrapping_pow(right))
        }
        Operator::And => (Some(left & right), left & right),
        Operator::Or => (Some(left | right), left | right),
        Operator::Xor => (Some(left ^ right), left ^ right),
        _ => return Err(RunError::NotSupported("this operator on integers")),
    };
    let largest = !smallest(kind);
    let fits = checked.is_some_and(|result| (smallest(kind)..=largest).contains(&result));
    Ok((!fits, Value::Int(wrapped)))
}

/// Like [`signed`].
fn unsigned(
    operator: BinaryOperatorKind,
    left: u128,
    right: Value,
    kind: InternalType,
) -> Result<(bool, Value), RunError> {
    use BinaryOperatorKind as Operator;

    if matches!(operator, Operator::ShiftLeft | Operator::ShiftRight) {
        let distance = distance(right, kind);
        let amount = distance.unwrap_or_default();
        let result = match operator {
            Operator::ShiftLeft => left.wrapping_shl(amount),
            _ => left.wrapping_shr(amount),
        };
        return Ok((distance.is_none(), Value::Uint(result)));
    }
    let Value::Uint(right) = right else {
        return Err(RunError::NotSupported("operands of two types"));
    };
    let (checked, wrapped) = match operator {
        Operator::Add => (left.checked_add(right), left.wrapping_add(right)),
        Operator::Sub => (left.checked_sub(right), left.wrapping_sub(right)),
        Operator::Mul => (left.checked_mul(right), left.wrapping_mul(right)),
        Operator::Div if right != 0 => (Some(left / right), left / right),
        Operator::Rem if right != 0 => (Some(left % right), left % right),
        Operator::Pow => {
            let right = exponent(right);
            (left.checked_pow(right), left.wrapping_pow(right))
        }
        Operator::And => (Some(left & right), left & right),
        Operator::Or => (Some(left | right), left | right),
        Operator::Xor => (Some(left ^ right), left ^ right),
        _ => return Err(RunError::NotSupported("this operator on integers")),
    };
    let largest = u128::MAX >> (128 - width(kind));
    let fits = checked.is_some_and(|result| result <= largest);
    Ok((!fits, Value::Uint(wrapped)))
}
