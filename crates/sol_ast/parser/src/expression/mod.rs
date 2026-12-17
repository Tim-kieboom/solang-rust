//! Expression machinery (GRAMMAR section 5): precedence climbing, prefix operators, postfix chains, ranges
//! and call arguments. The parser supplies the leaves and the arena through [`ExpressionHost`]:
//! `primary` is everything that starts an expression by itself (literals, names and their calls, `this`,
//! `(expr)`, blocks, `if` / `for` / `match`, array / tuple / struct literals).
//!
//! No operator is named in the loops: the one table lives in `ast` (`BinaryOperatorKind`).

mod match_expression;
mod primary;
#[cfg(test)]
mod tests;

pub(crate) use match_expression::match_expression;

use ast::{
    Argument, AssignType, Assoc, BinaryOperatorKind, Expression, ExpressionId, ExpressionKind,
    Fault, FaultKind, Spanned, UnaryOperatorKind,
};
use tokenizer::{
    Cursor,
    token::{Ident, Literal, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::{Precedence, collections::array::Arr, span::Span};

use crate::{
    AbortResult, HasCursor, Report, fault_at, generic_args_follow, list,
    support::{expect_symbol, expected, fault_here},
    type_arguments,
};

/// The lowest precedence a binary operator can have (ranges sit below it, at 0).
const FIRST_BINARY: Precedence = Precedence::new(1);

/// Whether `Name { .. }` may be read as a struct literal at this point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StructLiterals {
    Allowed,
    /// In the head of an `if`, `for` or `match`, where `name {` starts the body.
    Forbidden,
}

/// What the expression helpers need from the parser.
pub(crate) trait ExpressionHost<'source, 'sinks>: HasCursor<'source, 'sinks> {
    fn alloc_expression(&mut self, expression: Expression) -> ExpressionId;

    fn span_of(&mut self, id: ExpressionId) -> Span;

    /// One expression leaf: literal, name (with its call), `this`, `(expr)`, block, `if` / `for` / `match`,
    /// array / tuple / struct literal. Must consume at least one token or record a fault.
    fn primary(&mut self) -> AbortResult<ExpressionId>;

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
pub(crate) fn assign_operator(kind: &TokenKind) -> Option<AssignType> {
    match kind {
        TokenKind::Symbol(symbol) => AssignType::from_symbool(*symbol),
        _ => None,
    }
}

/// The binary operator at `kind`, if any. Ranges are not binary operators here (they have optional
/// operands and no chaining, see [`expression`]).
pub(crate) fn binary_operator(kind: &TokenKind) -> Option<BinaryOperatorKind> {
    let TokenKind::Symbol(symbol) = kind else {
        return None;
    };

    BinaryOperatorKind::from_symbol(*symbol).filter(|op| !op.is_range())
}

fn is_range_operator(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Symbol(Symbol::Range | Symbol::RangeInclusive)
    )
}

/// Whether `kind` can start an expression. `{` is deliberately not included: after a range `..` it would make
/// `for i in 0.. { }` ambiguous, a block as a range end must be parenthesised.
pub(crate) fn starts_expression(kind: &TokenKind) -> bool {
    match kind {
        TokenKind::Literal(_) | TokenKind::Ident(_) | TokenKind::InternalType(_) => true,
        TokenKind::Keyword(keyword) => matches!(
            keyword,
            Keyword::True
                | Keyword::False
                | Keyword::This
                | Keyword::If
                | Keyword::For
                | Keyword::Match
        ),
        TokenKind::Symbol(symbol) => matches!(
            symbol,
            Symbol::RoundOpen
                | Symbol::SquareOpen
                | Symbol::Sub
                | Symbol::Not
                | Symbol::And
                | Symbol::LogicalAnd
                | Symbol::Mul
                | Symbol::Pow
                | Symbol::Dot
        ),
        _ => false,
    }
}

/// A full expression, including a range (GRAMMAR 5.9). Records one fault and returns `Abort` when none starts.
pub(crate) fn expression<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<ExpressionId> {
    parser.nested(range_level)
}

/// `[expr] '..' [expr]`, lowest precedence, non-associative.
fn range_level<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<ExpressionId> {
    if is_range_operator(parser.cursor().kind()) {
        return range(parser, None);
    }

    let start = binary(parser, FIRST_BINARY)?;
    let cursor = parser.cursor();
    if is_range_operator(cursor.kind()) && !cursor.endline_before() {
        return range(parser, Some(start));
    }

    Ok(start)
}

/// At the `..` / `..=`. An end that starts on the next line is not taken: `r := 1..` ends the statement.
fn range<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    start: Option<ExpressionId>,
) -> AbortResult<ExpressionId> {
    let operator = parser.cursor().bump();
    let inclusive = matches!(operator.kind, TokenKind::Symbol(Symbol::RangeInclusive));

    let cursor = parser.cursor();
    let has_end = !cursor.endline_before() && starts_expression(cursor.kind());
    let end = if has_end {
        Some(parser.nested(|p| binary(p, FIRST_BINARY))?)
    } else {
        None
    };

    if inclusive && end.is_none() {
        return Err(fault_here(
            parser.cursor(),
            FaultKind::InclusiveRangeWithoutEnd,
        ));
    }

    if is_range_operator(parser.cursor().kind()) {
        return Err(fault_here(parser.cursor(), FaultKind::ChainedRange));
    }

    let mut span = operator.span;
    for id in [start, end].into_iter().flatten() {
        span = span.combine(parser.span_of(id));
    }

    Ok(parser.alloc_expression(Spanned::new(
        ExpressionKind::Range {
            start,
            end,
            inclusive,
        },
        span,
    )))
}

/// Precedence climbing over the binary operators of `ast`, operators of at least `min`.
///
/// - a token with `endline_before` ends the expression (a line starting with an operator is a new statement);
/// - the right operand may start on the next line (a newline after an operator is ignored);
/// - non-chainable operators (`a < b < c`) are a fault.
pub(crate) fn binary<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    min: Precedence,
) -> AbortResult<ExpressionId> {
    let mut left = unary(parser)?;
    loop {
        let cursor = parser.cursor();
        if cursor.endline_before() {
            break;
        }

        let Some(kind) = binary_operator(cursor.kind()) else {
            break;
        };

        let precedence = kind.precedence();
        if precedence < min {
            break;
        }

        let operator = Spanned::new(kind, cursor.bump().span);
        let next_min = match kind.assoc() {
            Assoc::Right => precedence,
            Assoc::Left | Assoc::None => precedence.increment(),
        };

        let right = parser.nested(|p| binary(p, next_min))?;
        let span = parser.span_of(left).combine(parser.span_of(right));
        left = parser.alloc_expression(Spanned::new(
            ExpressionKind::Binary {
                left,
                operator,
                right,
            },
            span,
        ));

        if kind.assoc() == Assoc::None {
            reject_chained(parser, precedence)?;
        }
    }

    Ok(left)
}

/// `a < b < c`: an operator that cannot chain must not be followed by another one of its level.
fn reject_chained<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    precedence: Precedence,
) -> AbortResult<()> {
    let cursor = parser.cursor();
    let chained = !cursor.endline_before()
        && binary_operator(cursor.kind())
            .is_some_and(|next| next.precedence() == precedence && next.assoc() == Assoc::None);
    if chained {
        return Err(fault_here(parser.cursor(), FaultKind::ChainedOperator));
    }

    Ok(())
}

/// Prefix operators `-` `!` `&` `&mut` `*`, then a postfix chain. A `-` that directly touches a number is a
/// negative literal (GRAMMAR 1.1).
pub(crate) fn unary<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<ExpressionId> {
    parser.nested(unary_inner)
}

fn unary_inner<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<ExpressionId> {
    let TokenKind::Symbol(symbol) = parser.cursor().kind().clone() else {
        return operand(parser);
    };

    match symbol {
        Symbol::Sub => {
            if let Some(literal) = negative_literal(parser)? {
                return postfix(parser, literal);
            }

            prefix(parser, |inner, span| ExpressionKind::Unary {
                left: inner,
                operator: Spanned::new(UnaryOperatorKind::Negative, span),
            })
        }
        Symbol::Not => prefix(parser, |inner, span| ExpressionKind::Unary {
            left: inner,
            operator: Spanned::new(UnaryOperatorKind::Not, span),
        }),
        Symbol::And => {
            let start = parser.cursor().bump().span;
            reference(parser, start)
        }
        // `&&x` is one token: a reference to a reference
        Symbol::LogicalAnd => {
            let start = parser.cursor().bump().span;
            let middle = reference(parser, start)?;
            let kind = ExpressionKind::Ref {
                left: middle,
                mutable: false,
            };
            Ok(wrap(parser, Some(start), kind, middle))
        }
        Symbol::Mul => prefix(parser, |inner, _| ExpressionKind::Deref(inner)),
        // `**x` is one token: a deref of a deref
        Symbol::Pow => {
            let start = Some(parser.cursor().bump().span);
            let inner = unary(parser)?;
            let middle = wrap(parser, start, ExpressionKind::Deref(inner), inner);
            Ok(wrap(parser, start, ExpressionKind::Deref(middle), middle))
        }
        _ => operand(parser),
    }
}

/// After the `&` at `start`: `[mut] operand`.
fn reference<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    start: Span,
) -> AbortResult<ExpressionId> {
    let mutable = parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut));
    let inner = unary(parser)?;
    let kind = ExpressionKind::Ref {
        left: inner,
        mutable,
    };
    Ok(wrap(parser, Some(start), kind, inner))
}

/// One prefix operator token, then its operand.
fn prefix<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    build: impl FnOnce(ExpressionId, Span) -> ExpressionKind,
) -> AbortResult<ExpressionId> {
    let operator_span = parser.cursor().bump().span;
    let inner = unary(parser)?;
    Ok(wrap(
        parser,
        Some(operator_span),
        build(inner, operator_span),
        inner,
    ))
}

/// Allocates `kind` spanning from `start` (if known) to the end of `inner`.
fn wrap<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    start: Option<Span>,
    kind: ExpressionKind,
    inner: ExpressionId,
) -> ExpressionId {
    let inner_span = parser.span_of(inner);
    let span = match start {
        Some(start) => start.combine(inner_span),
        None => inner_span,
    };
    parser.alloc_expression(Spanned::new(kind, span))
}

fn operand<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    p: &mut P,
) -> AbortResult<ExpressionId> {
    let base = p.primary()?;
    postfix(p, base)
}

/// `-` directly followed (no space) by a number: consumes both tokens and returns the negative literal.
/// `None` (nothing consumed) when it is not that. A number that does not fit is a fault (both tokens consumed).
pub(crate) fn fold_negative_literal(
    cursor: &mut Cursor<'_, '_, Fault>,
) -> AbortResult<Option<(Literal, Span)>> {
    if !cursor.at_symbol(Symbol::Sub) {
        return Ok(None);
    }

    let minus = cursor.token().clone();
    let number = cursor.nth(1).clone();
    if !number.touches(&minus) {
        return Ok(None);
    }

    let literal = match &number.kind {
        TokenKind::Literal(Literal::Uint(value)) => match negate(*value) {
            Some(value) => Literal::Int(value),
            None => {
                cursor.bump();
                cursor.bump();
                let span = minus.span.combine(number.span);
                let kind = FaultKind::IntegerOutOfRange;
                return Err(cursor.faults_mut().error(kind, span));
            }
        },
        TokenKind::Literal(Literal::Float(value)) => Literal::Float(-*value),
        _ => return Ok(None),
    };

    cursor.bump();
    cursor.bump();
    Ok(Some((literal, minus.span.combine(number.span))))
}

/// `-` directly followed (no space) by a number: one negative literal. `None` when it is a plain unary minus.
fn negative_literal<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Option<ExpressionId>> {
    let Some((literal, span)) = fold_negative_literal(parser.cursor())? else {
        return Ok(None);
    };

    Ok(Some(parser.alloc_expression(Spanned::new(
        ExpressionKind::Literal(literal),
        span,
    ))))
}

/// `.name`, `.name(args)`, `.copy`, `[index]`, `?` after `base`.
///
/// A `.` continues the expression across a newline (`object\n.method()`) but only when a member name follows
/// (a `.(` or `.{` on a new line is a literal that starts a new statement). `[` and `?` must be on the same
/// line.
pub(crate) fn postfix<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    mut base: ExpressionId,
) -> AbortResult<ExpressionId> {
    loop {
        let cursor = parser.cursor();
        let same_line = !cursor.endline_before();
        let TokenKind::Symbol(symbol) = cursor.kind().clone() else {
            return Ok(base);
        };

        base = match symbol {
            Symbol::Dot => {
                let follows = &cursor.nth(1).kind;
                let is_member = matches!(
                    follows,
                    TokenKind::Ident(_)
                        | TokenKind::Keyword(Keyword::Copy)
                        | TokenKind::Literal(Literal::Uint(_) | Literal::Float(_))
                );
                if !is_member {
                    return Ok(base);
                }

                member(parser, base)?
            }
            Symbol::SquareOpen if same_line => index(parser, base)?,
            Symbol::Question if same_line => {
                let end = parser.cursor().bump().span;
                let span = parser.span_of(base).combine(end);
                parser.alloc_expression(Spanned::new(ExpressionKind::Try(base), span))
            }
            _ => return Ok(base),
        };
    }
}

/// At the `.` of `.name`, `.name(args)` or `.copy`.
fn member<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    base: ExpressionId,
) -> AbortResult<ExpressionId> {
    parser.cursor().bump(); // `.`
    let token = parser.cursor().bump();
    let base_span = parser.span_of(base);

    let name = match token.kind {
        TokenKind::Keyword(Keyword::Copy) => {
            let span = base_span.combine(token.span);
            return Ok(parser.alloc_expression(Spanned::new(ExpressionKind::Copy(base), span)));
        }
        TokenKind::Ident(name) => name,
        // `t.0`: the field of a tuple, named by its position
        TokenKind::Literal(Literal::Uint(position)) => {
            let text = position.to_string();
            Ident::new(parser.cursor().factory_mut(), &text, token.span)
        }
        // `t.0.1` lexes as `t` `.` `0.1`
        TokenKind::Literal(Literal::Float(_)) => {
            let span = token.span;
            return Err(fault_at(
                parser.cursor(),
                FaultKind::ChainedTupleIndex,
                span,
            ));
        }
        _ => {
            return Err(fault_here(parser.cursor(), FaultKind::ExpectedMemberName));
        }
    };

    member_access(parser, base, name, token.span)
}

/// After `.name`: type arguments and a call (`.name<T>(args)`, `.name(args)`), or a plain field.
fn member_access<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    base: ExpressionId,
    name: Ident,
    name_span: Span,
) -> AbortResult<ExpressionId> {
    let base_span = parser.span_of(base);
    let cursor = parser.cursor();
    let mut generics = Arr::new();
    if cursor.at_symbol(Symbol::Lesser) && generic_args_follow(cursor) {
        generics = type_arguments(parser)?;
        if !parser.cursor().at_symbol(Symbol::RoundOpen) {
            return Err(expected(parser.cursor(), "`(` after the type arguments"));
        }
    }

    let cursor = parser.cursor();
    if cursor.at_symbol(Symbol::RoundOpen) && !cursor.endline_before() {
        let args = call_args(parser)?;
        let span = base_span.combine(parser.cursor().prev_span().unwrap_or(name_span));
        return Ok(parser.alloc_expression(Spanned::new(
            ExpressionKind::Call {
                name,
                generics,
                args,
                callee: Some(base),
            },
            span,
        )));
    }

    let span = base_span.combine(name_span);
    Ok(parser.alloc_expression(Spanned::new(
        ExpressionKind::Field { target: base, name },
        span,
    )))
}

/// At the `[` of `base[index]`. The index may be a range; an empty index is a fault.
fn index<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    base: ExpressionId,
) -> AbortResult<ExpressionId> {
    parser.cursor().bump(); // `[`
    if parser.cursor().at_symbol(Symbol::SquareClose) {
        return Err(fault_here(parser.cursor(), FaultKind::EmptyIndex));
    }

    let index = parser.with_struct_literals(StructLiterals::Allowed, expression)?;
    let close = expect_symbol(parser.cursor(), Symbol::SquareClose)?;
    let span = parser.span_of(base).combine(close.span);
    Ok(parser.alloc_expression(Spanned::new(
        ExpressionKind::Index {
            target: base,
            index,
        },
        span,
    )))
}

/// `( arg, ... )` with `arg = expr | IDENT ':' expr`. Named arguments follow all positional ones.
pub(crate) fn call_args<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Arr<Argument>> {
    let mut order = ArgumentOrder::Positional;
    let args = parser.with_struct_literals(StructLiterals::Allowed, |parser| {
        list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
            argument(parser, &mut order)
        })
    })?;
    Ok(Arr::from_vec(args))
}

/// Where a call's argument list is: named arguments must follow all positional ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArgumentOrder {
    /// No named argument yet.
    Positional,
    /// A named argument was seen, so a positional one is a fault.
    Named,
}

fn argument<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    order: &mut ArgumentOrder,
) -> AbortResult<Argument> {
    let cursor = parser.cursor();
    let name = match cursor.kind().clone() {
        TokenKind::Ident(name)
            if matches!(cursor.nth(1).kind, TokenKind::Symbol(Symbol::Colon)) =>
        {
            Some(name)
        }
        _ => None,
    };

    if let Some(name) = name {
        parser.cursor().bump(); // the name
        parser.cursor().bump(); // `:`
        *order = ArgumentOrder::Named;
        let value = expression(parser)?;
        return Ok(Argument {
            name: Some(name),
            value,
        });
    }

    let start = parser.cursor().span();
    let value = expression(parser)?;
    if *order == ArgumentOrder::Named {
        let kind = FaultKind::PositionalAfterNamed;
        return Err(fault_at(parser.cursor(), kind, start));
    }

    Ok(Argument { name: None, value })
}

/// `-value` as an `i64`, `None` when it does not fit.
fn negate(value: u128) -> Option<i64> {
    let signed = i128::try_from(value).ok()?;
    i64::try_from(-signed).ok()
}
