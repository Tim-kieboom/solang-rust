//! What can only be checked when every type of a body is known: the range of a number and the types an
//! operator works on.

use thir::Type;
use vocab::InternalType;

use crate::infer::{is_float, is_integer};

/// The value of a number literal, whatever its type.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Number {
    Signed(i128),
    Unsigned(u128),
    Float(f64),
}

/// The types an operator is built in for.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Requirement {
    Numeric,
    /// prefix `-`
    Signed,
    Integer,
    Bool,
    BoolOrInteger,
    /// `==` and `!=`
    Equatable,
    /// `<` and the like
    Ordered,
}

impl Requirement {
    /// `c_type` says that `type` is one of `std.ffi`, which has the comparisons and no other operator.
    pub(crate) fn holds(self, r#type: &Type, c_type: bool) -> bool {
        if c_type {
            return matches!(self, Self::Equatable | Self::Ordered);
        }
        let primitive = match r#type {
            // reported where the error was made
            Type::Error => return true,
            Type::Primitive(primitive) => *primitive,
            _ => return false,
        };
        let numeric = is_integer(primitive) || is_float(primitive);
        let bool = primitive == InternalType::Bool;
        let char = primitive == InternalType::Char;
        match self {
            Self::Numeric => numeric,
            Self::Signed => numeric && minimum(primitive) < 0,
            Self::Integer => is_integer(primitive),
            Self::Bool => bool,
            Self::BoolOrInteger => bool || is_integer(primitive),
            Self::Equatable => numeric || bool || char,
            Self::Ordered => numeric || char,
        }
    }
}

impl Number {
    /// Whether the number is an integer from `low` to `high`.
    pub(crate) fn within(self, (low, high): (i128, u128)) -> bool {
        match self {
            Self::Signed(value) if value < 0 => value >= low,
            Self::Signed(value) => value as u128 <= high,
            Self::Unsigned(value) => value <= high,
            Self::Float(_) => true,
        }
    }

    /// Whether the number is a value of `primitive`, `int` and `uint` as the target has them
    /// ([`vocab::Target::fixed_width`]).
    pub(crate) fn fits(self, primitive: InternalType) -> bool {
        match self {
            Self::Signed(value) if value < 0 => {
                !is_integer(primitive) || value >= minimum(primitive)
            }
            Self::Signed(value) => Self::Unsigned(value as u128).fits(primitive),
            Self::Unsigned(value) => !is_integer(primitive) || value <= maximum(primitive),
            Self::Float(value) => {
                primitive != InternalType::F32 || !value.is_finite() || (value as f32).is_finite()
            }
        }
    }
}

pub(crate) fn minimum(primitive: InternalType) -> i128 {
    use InternalType::*;
    match primitive {
        I8 => i8::MIN.into(),
        I16 => i16::MIN.into(),
        I32 => i32::MIN.into(),
        Int | I64 => i64::MIN.into(),
        I128 => i128::MIN,
        F32 | F64 => i128::MIN,
        _ => 0,
    }
}

pub(crate) fn maximum(primitive: InternalType) -> u128 {
    use InternalType::*;
    match primitive {
        U8 => u8::MAX.into(),
        U16 => u16::MAX.into(),
        U32 => u32::MAX.into(),
        Uint | U64 => u64::MAX.into(),
        U128 => u128::MAX,
        I8 => i8::MAX as u128,
        I16 => i16::MAX as u128,
        I32 => i32::MAX as u128,
        Int | I64 => i64::MAX as u128,
        I128 => i128::MAX as u128,
        _ => 0,
    }
}
