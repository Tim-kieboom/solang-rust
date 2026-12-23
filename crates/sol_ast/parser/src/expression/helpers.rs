use ast::{AssignOperator, BinaryOperatorKind, BodyId, DeclarePattern, Expression, ExpressionId};
use tokenizer::token::{
    Ident, TokenKind, internal_type::InternalType, keyword::Keyword, symbol::Symbol,
};
use utils::span::Span;

use crate::{AbortResult, HasCursor};

/// Whether `Name { .. }` may be read as a struct literal at this point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StructLiterals {
    Allowed,
    /// In the head of an `if`, `for` or `match`, where `name {` starts the body.
    Forbidden,
    /// In a contract clause (`requires`, `ensures`): the body block may follow on the same line, so no struct
    /// literal, but nothing continues from a `{` that is not the body, so a variant block (`.Some{..}`) is fine.
    Contract,
}

/// The parts of a closure block: `{ weak w, params => body }`.
pub(crate) struct ClosureParts {
    pub(crate) weak: Vec<Ident>,
    /// `None` for the implicit `it`, empty for `{=> body}`.
    pub(crate) params: Option<Vec<DeclarePattern>>,
    pub(crate) body: BodyId,
}

/// What the expression helpers need from the parser.
pub(crate) trait ExpressionHost<'source, 'sinks>: HasCursor<'source, 'sinks> {
    fn alloc_expression(&mut self, expression: Expression) -> ExpressionId;

    fn span_of(&mut self, id: ExpressionId) -> Span;

    /// One expression leaf: literal, name (with its call), `this`, `(expr)`, block, `if` / `for` / `match`,
    /// array / tuple / struct literal. Must consume at least one token or record a fault.
    fn primary(&mut self) -> AbortResult<ExpressionId>;

    /// The block of a variant chain (GRAMMAR 5.8), at the `{`: `{ statements }` or `{ name => statements }`.
    fn variant_block(&mut self) -> AbortResult<(Option<Ident>, BodyId)>;

    /// The block of a closure (GRAMMAR 5.10), at the `{`: `{ body }` or `{ params => body }`. The parameters
    /// are `None` for the implicit `it`.
    fn closure_block(&mut self) -> AbortResult<ClosureParts>;

    /// False in the head of an `if`, `for` or `match`, where a `{` is the block of the statement and never
    /// continues the expression (GRAMMAR 5.4, O102). A host without conditions is always in a body.
    fn in_body(&self) -> bool {
        true
    }

    /// Runs `f` with struct literals allowed or not. They are not allowed in the head of an `if`, `for` or
    /// `match` (`if x {` is not a struct literal), and allowed again inside any bracket. A host without
    /// struct literals can ignore this.
    fn with_struct_literals<T>(
        &mut self,
        _literals: StructLiterals,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T
    where
        Self: Sized,
    {
        f(self)
    }
}

/// The assignment operator at `kind`, if any (`=`, `+=`, ...). Assignment is a statement, so the statement
/// parser calls this after parsing a place expression.
pub(crate) fn assign_operator(kind: &TokenKind) -> Option<AssignOperator> {
    match kind {
        TokenKind::Symbol(symbol) => symbol.as_str().parse().ok(),
        _ => None,
    }
}

/// The binary operator at `kind`, if any. Ranges are not binary operators here (they have optional
/// operands and no chaining, see [`expression`]).
pub(crate) fn binary_operator(kind: &TokenKind) -> Option<BinaryOperatorKind> {
    let symbol = match kind {
        TokenKind::Symbol(symbol) => symbol,
        TokenKind::Keyword(Keyword::Implies) => return Some(BinaryOperatorKind::Implies),
        _ => return None,
    };

    symbol
        .as_str()
        .parse::<BinaryOperatorKind>()
        .ok()
        .filter(|op| !op.is_range())
}

/// Where a call's argument list is: named arguments must follow all positional ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArgumentOrder {
    /// No named argument yet.
    Positional,
    /// A named argument was seen, so a positional one is a fault.
    Named,
    /// A struct update (`..` or `..base`) was seen: it is the last argument, nothing may follow it.
    Update,
}

pub(super) fn is_range_operator(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Symbol(Symbol::Range | Symbol::RangeInclusive)
    )
}

/// `-value` as an `i64`, `None` when it does not fit.
pub(super) fn negate(value: u128) -> Option<i64> {
    let signed = i128::try_from(value).ok()?;
    i64::try_from(-signed).ok()
}

/// Whether an integer literal fits the type of its suffix. `negative` is a `-` folded into the literal
/// (GRAMMAR 1.1): the minimum of a signed type (`-128i8`) is only reachable that way. `uint` and `int` are
/// 64 bits. Suffixes that are not integer types (`f32`, ..) always fit.
pub(super) fn fits_suffix(value: u128, suffix: InternalType, negative: bool) -> bool {
    let (bits, signed) = match suffix {
        InternalType::U8 => (8, false),
        InternalType::U16 => (16, false),
        InternalType::U32 => (32, false),
        InternalType::U64 | InternalType::Uint => (64, false),
        InternalType::U128 => (128, false),
        InternalType::I8 => (8, true),
        InternalType::I16 => (16, true),
        InternalType::I32 => (32, true),
        InternalType::I64 | InternalType::Int => (64, true),
        InternalType::I128 => (128, true),
        _ => return true,
    };

    if !signed {
        return !negative && (bits == 128 || value < 1u128 << bits);
    }

    // `-2^(bits - 1)..=2^(bits - 1) - 1`
    let magnitude_limit = 1u128 << (bits - 1);
    if negative {
        value <= magnitude_limit
    } else {
        value < magnitude_limit
    }
}
