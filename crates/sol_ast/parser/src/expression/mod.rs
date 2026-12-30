//! Expression machinery (GRAMMAR section 5): precedence climbing, prefix operators, postfix chains, ranges
//! and call arguments. The parser supplies the leaves and the arena through [`ExpressionHost`]:
//! `primary` is everything that starts an expression by itself (literals, names and their calls, `this`,
//! `(expr)`, blocks, `if` / `for` / `match`, array / tuple / struct literals).
//!
//! No operator is named in the loops: the one table lives in `ast` (`BinaryOperatorKind`).

mod helpers;
mod match_expression;
mod primary;
#[cfg(test)]
mod tests;
pub(crate) use super::expression::helpers::*;
pub(crate) use match_expression::{match_expression, match_pattern};

use ast::{
    Argument, Assoc, BinaryOperatorKind, Expression, ExpressionId, ExpressionKind, IsKind, Mutable,
    RangeKind, Spanned, UnaryOperatorKind, VariantMode,
};
use tokenizer::token::{
    Ident, Literal, NumberValue, SuffixedNumber, TokenKind, keyword::Keyword, symbol::Symbol,
};
use utils::{Precedence, collections::array::Arr, span::Span};

use crate::{
    AbortResult, FaultCursor, FaultKind, Report, at_statement_end, fault_at, generic_args_follow,
    list_ending,
    support::{expect_symbol, expected, fault_here},
    try_lifetime,
    ty::generic_arguments_type_only,
};

/// The lowest precedence a binary operator can have (ranges sit below it, at 0).
const FIRST_BINARY: Precedence = Precedence::new(1);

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
                | Keyword::Const
                | Keyword::If
                | Keyword::For
                | Keyword::Match
                | Keyword::Async
                | Keyword::Task
                | Keyword::Spawn
                | Keyword::Crate
                | Keyword::Extern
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

/// Precedence climbing over the binary operators of `ast`, operators of at least `min`.
///
/// - a token with `endline_before` ends the expression, unless it is a binary-only operator: a line may start
///   with `&&` `||` `==` `>` ... and continues the previous line (GRAMMAR 1.2). Operators with a prefix form
///   (`-` `+` `*` `&` `..`) start a new statement, and so does `<`: `<&str>.(x)` and `<T> [..]T::{` begin with it;
/// - the right operand may start on the next line (a newline after an operator is ignored);
/// - non-chainable operators (`a < b < c`) are a fault.
pub(crate) fn binary<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    min: Precedence,
) -> AbortResult<ExpressionId> {
    let mut left = unary(parser)?;
    loop {
        let cursor = parser.cursor();
        if cursor.at(&TokenKind::Keyword(Keyword::Is)) && IS_PRECEDENCE >= min {
            left = is_test(parser, left)?;
            continue;
        }

        let Some(kind) = binary_operator(cursor.kind()) else {
            break;
        };

        if cursor.endline_before() && !continues_line(kind) {
            break;
        }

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

/// `is` binds like the comparison operators (GRAMMAR 5) and is not chainable: one level, taken from the AST table.
const IS_PRECEDENCE: Precedence = BinaryOperatorKind::Eq.precedence();

/// `value is [not] pattern`, at the `is`. The right side is a pattern, not an expression (GRAMMAR 5.6).
fn is_test<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    value: ExpressionId,
) -> AbortResult<ExpressionId> {
    parser.cursor().bump_keyword(Keyword::Is);
    let cursor = parser.cursor();
    // `not` is only special directly after `is`
    let negated = matches!(cursor.kind(), TokenKind::Ident(name) if name.as_str() == "not")
        && !matches!(
            cursor.nth(1).kind,
            TokenKind::Symbol(Symbol::Arrow | Symbol::Comma | Symbol::At)
        );
    if negated {
        cursor.bump();
    }

    let pattern = match_pattern(parser)?;
    reject_chained(parser, IS_PRECEDENCE)?;
    let span = parser.span_of(value).combine(pattern.span);
    let kind = ExpressionKind::Is {
        value,
        pattern,
        kind: if negated { IsKind::IsNot } else { IsKind::Is },
    };
    Ok(parser.alloc_expression(Spanned::new(kind, span)))
}

/// Whether a line may start with this operator and continue the previous line: only the operators
/// that have no prefix form (GRAMMAR 1.2). `a\n-b` is two statements, `a\n&& b` is one.
fn continues_line(kind: BinaryOperatorKind) -> bool {
    !matches!(
        kind,
        BinaryOperatorKind::Add
            | BinaryOperatorKind::Sub
            | BinaryOperatorKind::Mul
            | BinaryOperatorKind::And
            | BinaryOperatorKind::Lesser
    )
}

/// Prefix operators `-` `!` `&` `&mut` `*`, then a postfix chain. A `-` that directly touches a number is a
/// negative literal (GRAMMAR 1.1).
pub(crate) fn unary<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<ExpressionId> {
    parser.nested(unary_inner)
}

/// `-` directly followed (no space) by a number: consumes both tokens and returns the negative literal.
/// `None` (nothing consumed) when it is not that. A number that does not fit is a fault (both tokens consumed).
pub(crate) fn fold_negative_literal(
    cursor: &mut FaultCursor,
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
                let kind = FaultKind::LiteralOutOfRange;
                return Err(cursor.faults_mut().error(kind, span));
            }
        },
        TokenKind::Literal(Literal::Float(value)) => Literal::Float(-*value),
        TokenKind::Literal(Literal::Suffixed(SuffixedNumber {
            value: NumberValue::Uint(value),
            suffix,
        })) => {
            cursor.bump();
            cursor.bump();
            let span = minus.span.combine(number.span);
            if !fits_suffix(*value, *suffix, true) {
                let kind = FaultKind::LiteralOutOfRange;
                return Err(cursor.faults_mut().error(kind, span));
            }

            let value = NumberValue::Int(0i128.wrapping_sub_unsigned(*value));
            let suffix = *suffix;
            let literal = Literal::Suffixed(SuffixedNumber { value, suffix });
            return Ok(Some((literal, span)));
        }
        TokenKind::Literal(Literal::Suffixed(SuffixedNumber {
            value: NumberValue::Float(value),
            suffix,
        })) => Literal::Suffixed(SuffixedNumber {
            value: NumberValue::Float(-*value),
            suffix: *suffix,
        }),
        _ => return Ok(None),
    };

    cursor.bump();
    cursor.bump();
    Ok(Some((literal, minus.span.combine(number.span))))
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
    // whether `base` is a `.Variant{..}` written just before, not one in parentheses (GRAMMAR 5.8)
    let mut chain_open = false;
    // `.await` takes no arguments: a `(` right after it is left for the statement to report
    let mut awaited = false;
    loop {
        let after_await = std::mem::take(&mut awaited);
        let continues = std::mem::take(&mut chain_open);
        // in the head of an `if`, `for` or `match` a `{` is the block of the statement: a variant block needs
        // parentheses there
        let in_body = parser.in_body();
        let cursor = parser.cursor();
        let same_line = !cursor.endline_before();
        let TokenKind::Symbol(symbol) = *cursor.kind() else {
            return Ok(base);
        };
        let at_variant_block = in_body && variant_block_follows(cursor);

        base = match symbol {
            Symbol::Dot if at_variant_block => {
                // `.else` ends the chain it is in
                chain_open = matches!(cursor.nth(1).kind, TokenKind::Ident(_));
                variant_access(parser, base, VariantMode::Match, continues)?
            }
            Symbol::ThinArrow if at_variant_block => {
                variant_access(parser, base, VariantMode::Map, false)?
            }
            Symbol::Dot => {
                if cursor.nth(1).kind == TokenKind::Keyword(Keyword::Await) {
                    let start = parser.span_of(base);
                    parser.cursor().bump_symbol(Symbol::Dot);
                    let end = parser.cursor().bump_keyword(Keyword::Await).span;
                    base = parser.alloc_expression(Spanned::new(
                        ExpressionKind::Await(base),
                        start.combine(end),
                    ));
                    awaited = true;
                    continue;
                }

                let follows = &cursor.nth(1).kind;
                let is_member = matches!(
                    follows,
                    TokenKind::Ident(_)
                        | TokenKind::Keyword(Keyword::Copy | Keyword::Type)
                        | TokenKind::Literal(Literal::Uint(_) | Literal::Float(_))
                );
                if !is_member {
                    if let TokenKind::Keyword(keyword) = follows {
                        let keyword = *keyword;
                        return Err(fault_here(
                            parser.cursor(),
                            FaultKind::ReservedKeyword(keyword.as_str().into()),
                        ));
                    }

                    return Ok(base);
                }

                member(parser, base)?
            }
            Symbol::SquareOpen if same_line => index(parser, base)?,
            Symbol::RoundOpen if same_line && !after_await => {
                let args = call_args(parser)?;
                let start = parser.span_of(base);
                let end = parser.cursor().prev_span().unwrap_or(start);
                let kind = ExpressionKind::CallValue { callee: base, args };
                parser.alloc_expression(Spanned::new(kind, start.combine(end)))
            }
            Symbol::Question if same_line => {
                let end = parser.cursor().bump().span;
                let span = parser.span_of(base).combine(end);
                parser.alloc_expression(Spanned::new(ExpressionKind::Try(base), span))
            }
            _ => return Ok(base),
        };
    }
}

/// At `.` or `->`: whether a variant block follows, `.Name{` or `.else{` with the `{` touching the name.
fn variant_block_follows(cursor: &mut FaultCursor) -> bool {
    let is_name = match &cursor.nth(1).kind {
        TokenKind::Ident(ident) => ident.starts_with_capital(),
        TokenKind::Keyword(Keyword::Else) => true,
        _ => false,
    };

    is_name
        && cursor.nth(2).kind == TokenKind::Symbol(Symbol::CurlyOpen)
        && cursor.touches_nth(1, 2)
}

/// `.Name{..}`, `->Name{..}` or `.else{..}`, at the `.` or `->` (GRAMMAR 5.8).
fn variant_access<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    value: ExpressionId,
    mode: VariantMode,
    continues: bool,
) -> AbortResult<ExpressionId> {
    parser.cursor().bump(); // `.` or `->`
    let name_token = parser.cursor().bump();
    let (binding, body) = parser.variant_block()?;
    let span = parser
        .span_of(value)
        .combine(parser.cursor().prev_span().unwrap_or(name_token.span));
    let kind = match name_token.kind {
        TokenKind::Ident(name) => ExpressionKind::VariantAccess {
            value,
            name,
            binding,
            body,
            mode,
            continues,
        },
        _ if mode == VariantMode::Map => {
            return Err(fault_here(parser.cursor(), FaultKind::ExpectedMemberName));
        }
        _ => ExpressionKind::VariantElse {
            value,
            body,
            continues,
        },
    };
    Ok(parser.alloc_expression(Spanned::new(kind, span)))
}

/// `( arg, ... )` with `arg = expr | IDENT ':' expr`. Named arguments follow all positional ones.
pub(crate) fn call_args<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Arr<Argument>> {
    let mut order = ArgumentOrder::Positional;
    let args = parser.with_place(Place::Body, |parser| {
        list_ending(
            parser,
            Symbol::RoundOpen,
            Symbol::RoundClose,
            &mut order,
            argument,
            // after a struct update no `,` is asked for before a `)` on the next line
            |order| *order == ArgumentOrder::Update,
        )
    })?;
    Ok(Arr::from_vec(args))
}

/// `break` and `continue`.
pub(crate) fn jump_expression<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Expression> {
    const BREAK: TokenKind = TokenKind::Keyword(Keyword::Break);
    const CONTINUE: TokenKind = TokenKind::Keyword(Keyword::Continue);

    let cursor = parser.cursor();
    let token = cursor.bump();

    let label = try_lifetime(cursor);
    let value = if !at_statement_end(cursor) && starts_expression(cursor.kind()) {
        if token.kind == CONTINUE {
            return Err(fault_here(cursor, FaultKind::ContinueWithValue));
        }

        Some(expression(parser)?)
    } else {
        None
    };

    let span = match value {
        Some(value) => token.span.combine(parser.span_of(value)),
        None => token.span,
    };
    let kind = match token.kind {
        BREAK => ExpressionKind::Break { label, value },
        _ => ExpressionKind::Continue { label },
    };

    Ok(Expression::new(kind, span))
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
    let kind = RangeKind::from_inclusive(matches!(
        operator.kind,
        TokenKind::Symbol(Symbol::RangeInclusive)
    ));

    let cursor = parser.cursor();
    let has_end = !cursor.endline_before() && starts_expression(cursor.kind());
    let end = if has_end {
        Some(parser.nested(|p| binary(p, FIRST_BINARY))?)
    } else {
        None
    };

    if kind.is_inclusive() && end.is_none() {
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
        ExpressionKind::Range { start, end, kind },
        span,
    )))
}

/// `a < b < c`: an operator that cannot chain must not be followed by another one of its level.
fn reject_chained<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    precedence: Precedence,
) -> AbortResult<()> {
    let cursor = parser.cursor();
    let chained = !cursor.endline_before()
        && (binary_operator(cursor.kind())
            .is_some_and(|next| next.precedence() == precedence && next.assoc() == Assoc::None)
            || (precedence == IS_PRECEDENCE && cursor.at(&TokenKind::Keyword(Keyword::Is))));
    if chained {
        return Err(fault_here(parser.cursor(), FaultKind::ChainedOperator));
    }

    Ok(())
}

fn unary_inner<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<ExpressionId> {
    let TokenKind::Symbol(symbol) = *parser.cursor().kind() else {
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
                mutable: Mutable::Immut,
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
    let mutable = Mutable::from_keyword(parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut)));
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

/// At the `.` of `.name`, `.name(args)` or `.copy`.
fn member<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    base: ExpressionId,
) -> AbortResult<ExpressionId> {
    parser.cursor().bump_symbol(Symbol::Dot);
    let token = parser.cursor().bump();
    let base_span = parser.span_of(base);

    let name = match token.kind {
        TokenKind::Keyword(Keyword::Copy) => {
            let span = base_span.combine(token.span);
            return Ok(parser.alloc_expression(Spanned::new(ExpressionKind::Copy(base), span)));
        }
        TokenKind::Keyword(Keyword::Type) => {
            let span = base_span.combine(token.span);
            return Ok(parser.alloc_expression(Spanned::new(ExpressionKind::TypeInfo(base), span)));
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
        generics = generic_arguments_type_only(parser)?;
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
                args,
                generics,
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
    parser.cursor().bump_symbol(Symbol::SquareOpen);
    if parser.cursor().at_symbol(Symbol::SquareClose) {
        return Err(fault_here(parser.cursor(), FaultKind::EmptyIndex));
    }

    let index = parser.with_place(Place::Body, expression)?;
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
        if *order == ArgumentOrder::Update {
            return Err(fault_here(parser.cursor(), FaultKind::UpdateNotLast));
        }

        parser.cursor().bump(); // the name
        parser.cursor().bump_symbol(Symbol::Colon);
        *order = ArgumentOrder::Named;
        // `name:` alone is `name: name` (GRAMMAR 5.7)
        let cursor = parser.cursor();
        if cursor.at_symbol(Symbol::Comma) || cursor.at_symbol(Symbol::RoundClose) {
            let span = name.span;
            let kind = ExpressionKind::Binding(ast::VariablePattern::Variable(name.clone()));
            let value = parser.alloc_expression(Spanned::new(kind, span));
            return Ok(Argument {
                name: Some(name),
                value,
            });
        }

        let value = expression(parser)?;
        return Ok(Argument {
            name: Some(name),
            value,
        });
    }

    let start = parser.cursor().span();
    // a struct update after the named arguments: `..` fills from the declared defaults, `..base` from the value
    // of `base` (GRAMMAR 5.7, 5.36); it is the last argument
    if *order != ArgumentOrder::Positional && parser.cursor().at_symbol(Symbol::Range) {
        if *order == ArgumentOrder::Update {
            return Err(fault_here(parser.cursor(), FaultKind::UpdateNotLast));
        }

        *order = ArgumentOrder::Update;
        let value = if at_update_end(parser.cursor()) {
            let span = parser.cursor().bump().span;
            let kind = ExpressionKind::Range {
                start: None,
                end: None,
                kind: RangeKind::Exclusive,
            };
            parser.alloc_expression(Spanned::new(kind, span))
        } else {
            expression(parser)?
        };
        return Ok(Argument { name: None, value });
    }

    let value = expression(parser)?;
    if *order != ArgumentOrder::Positional {
        let kind = FaultKind::PositionalAfterNamed;
        return Err(fault_at(parser.cursor(), kind, start));
    }

    Ok(Argument { name: None, value })
}

/// A `..` that stands alone: followed by `,` or the `)`.
fn at_update_end(cursor: &mut FaultCursor) -> bool {
    cursor.at_symbol(Symbol::Range)
        && matches!(
            cursor.nth(1).kind,
            TokenKind::Symbol(Symbol::Comma | Symbol::RoundClose)
        )
}
