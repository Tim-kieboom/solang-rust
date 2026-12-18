//! `match` (GRAMMAR 5.6): the subject, the arms, and the patterns of an arm.
//!
//! ```text
//! match      = 'match' expression '{' arm* '}'
//! arm        = pattern [ 'if' expression ] '=>' expression ( ',' | newline )
//! pattern    = alternative ( '|' alternative )*
//! alternative = '_' | IDENT | literal | range | '(' sep(pattern, ',') ')'
//! range      = literal ( '..' | '..=' ) [ literal ]  |  ( '..' | '..=' ) literal
//! ```

use ast::{
    ExpressionId, ExpressionKind, Fault, FaultKind, Match, MatchArm, MatchPattern,
    MatchPatternKind, Spanned,
};
use tokenizer::{
    Cursor,
    token::{Literal, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::{collections::array::Arr, span::Span};

use crate::{
    Abort, AbortResult, ExpressionHost, Progress, StructLiterals, expect_symbol, expected,
    expression,
    expression::{fold_negative_literal, starts_expression},
    fault_here, is_discard, list,
};

type SourceCursor<'source, 'sinks> = Cursor<'source, 'sinks, Fault>;

/// `match subject { arms }`, at the `match` keyword. An arm that fails is skipped (its fault is recorded),
/// so one bad arm does not hide the next one.
pub(crate) fn match_expression<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Match> {
    parser.cursor().bump(); // `match`
    let subject = parser.with_struct_literals(StructLiterals::Forbidden, expression)?;
    expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;
    let arms = parser.with_struct_literals(StructLiterals::Allowed, match_arms);
    expect_symbol(parser.cursor(), Symbol::CurlyClose)?;

    Ok(Match {
        subject,
        arms: Arr::from_vec(arms),
    })
}

/// Arms up to the `}` (not consumed) or the end of the file. Arms are separated by `,` or a newline.
fn match_arms<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> Vec<MatchArm> {
    let mut arms = vec![];
    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        if cursor.at_endfile() || cursor.at_symbol(Symbol::CurlyClose) {
            return arms;
        }

        if cursor.at_symbol(Symbol::Comma) {
            let _ = fault_here(cursor, FaultKind::EmptyMatchArm);
            cursor.bump();
            progress.ensure(cursor);
            continue;
        }

        let start = cursor.position();
        match match_arm(parser) {
            Ok(arm) => {
                arms.push(arm);
                let cursor = parser.cursor();
                let ended = cursor.eat_symbol(Symbol::Comma)
                    || cursor.at_symbol(Symbol::CurlyClose)
                    || cursor.endline_before()
                    || cursor.at_endfile();
                if !ended {
                    let _ = fault_here(cursor, FaultKind::ExpectedMatchArmEnd);
                    skip_arm(cursor, start);
                }
            }
            Err(Abort) => skip_arm(parser.cursor(), start),
        }

        progress.ensure(parser.cursor());
    }
}

/// Recovery after a broken arm: skips to the `,` that ends it (consumed), or to the start of the next line, or
/// to the `}` of the match (not consumed). Brackets are skipped as a whole. Consumes a token when the broken arm
/// consumed nothing, so the arm loop always moves on.
fn skip_arm(cursor: &mut SourceCursor, start: usize) {
    if cursor.position() == start && !cursor.at_endfile() && !cursor.at_symbol(Symbol::CurlyClose) {
        cursor.bump();
    }

    loop {
        if cursor.at_endfile() || cursor.at_symbol(Symbol::CurlyClose) || cursor.endline_before() {
            return;
        }

        if cursor.eat_symbol(Symbol::Comma) {
            return;
        }

        match cursor.matching_close() {
            Some(close) => {
                for _ in 0..=close {
                    cursor.bump();
                }
            }
            None => {
                cursor.bump();
            }
        }
    }
}

/// `pattern [if guard] => body`
fn match_arm<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<MatchArm> {
    let start = parser.cursor().span();
    let pattern = match_pattern(parser)?;
    let guard = if parser.cursor().eat(&TokenKind::Keyword(Keyword::If)) {
        Some(expression(parser)?)
    } else {
        None
    };

    expect_symbol(parser.cursor(), Symbol::Arrow)?;
    let body = arm_body(parser)?;
    let span = start.combine(parser.span_of(body));
    Ok(MatchArm {
        pattern,
        guard,
        body,
        span,
    })
}

/// An expression, or a jump: `return [value]`, `break`, `continue`. A jump is not an operand, so it is only
/// allowed here, as the whole body of an arm.
fn arm_body<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<ExpressionId> {
    let start = parser.cursor().span();
    let kind = match parser.cursor().kind() {
        TokenKind::Keyword(Keyword::Return) => {
            parser.cursor().bump();
            let cursor = parser.cursor();
            let has_value = !cursor.endline_before() && starts_expression(cursor.kind());
            let value = if has_value {
                Some(expression(parser)?)
            } else {
                None
            };
            ExpressionKind::Return(value)
        }
        TokenKind::Keyword(Keyword::Break | Keyword::Continue) => {
            let jump = parser.cursor().bump();
            let cursor = parser.cursor();
            if !cursor.endline_before() && starts_expression(cursor.kind()) {
                return Err(fault_here(cursor, FaultKind::JumpWithValue));
            }

            match jump.kind {
                TokenKind::Keyword(Keyword::Break) => ExpressionKind::Break {
                    label: None,
                    value: None,
                },
                _ => ExpressionKind::Continue { label: None },
            }
        }
        _ => return expression(parser),
    };

    let span = span_since(parser.cursor(), start);
    Ok(parser.alloc_expression(Spanned::new(kind, span)))
}

/// `alternative ('|' alternative)*`
pub(crate) fn match_pattern<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<MatchPattern> {
    parser.nested(|parser| {
        let start = parser.cursor().span();
        let first = alternative(parser)?;
        if !parser.cursor().at_symbol(Symbol::Or) {
            return Ok(first);
        }

        let mut alternatives = vec![first];
        while parser.cursor().eat_symbol(Symbol::Or) {
            alternatives.push(alternative(parser)?);
        }

        let span = span_since(parser.cursor(), start);
        Ok(Spanned::new(
            MatchPatternKind::Or(Arr::from_vec(alternatives)),
            span,
        ))
    })
}

fn alternative<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<MatchPattern> {
    let cursor = parser.cursor();
    let start = cursor.span();

    match cursor.kind().clone() {
        TokenKind::Ident(name) => {
            cursor.bump();
            let kind = if is_discard(&name) {
                MatchPatternKind::Wildcard
            } else {
                MatchPatternKind::Binding(name)
            };
            Ok(Spanned::new(kind, start))
        }
        TokenKind::Symbol(Symbol::RoundOpen) => tuple(parser),
        TokenKind::Symbol(Symbol::Range | Symbol::RangeInclusive) => {
            open_start_range(cursor, start)
        }
        _ if at_pattern_literal(cursor) => literal_or_range(cursor, start),
        _ => Err(expected(cursor, "a pattern")),
    }
}

/// `..5` or `..=5`, at the range operator.
fn open_start_range(cursor: &mut SourceCursor, start: Span) -> AbortResult<MatchPattern> {
    let inclusive = cursor.bump().kind == TokenKind::Symbol(Symbol::RangeInclusive);
    let end = pattern_literal(cursor)?;
    let kind = MatchPatternKind::Range {
        start: None,
        end: Some(end),
        inclusive,
    };
    Ok(Spanned::new(kind, span_since(cursor, start)))
}

/// A literal, or a range that starts with one: `5`, `1..5`, `1..=5`, `1..`.
fn literal_or_range(cursor: &mut SourceCursor, start: Span) -> AbortResult<MatchPattern> {
    let literal = pattern_literal(cursor)?;
    if !(cursor.at_symbol(Symbol::Range) || cursor.at_symbol(Symbol::RangeInclusive)) {
        let kind = MatchPatternKind::Literal(literal);
        return Ok(Spanned::new(kind, span_since(cursor, start)));
    }

    let inclusive = cursor.bump().kind == TokenKind::Symbol(Symbol::RangeInclusive);
    let end = if at_pattern_literal(cursor) {
        Some(pattern_literal(cursor)?)
    } else if inclusive {
        return Err(fault_here(cursor, FaultKind::InclusiveRangeWithoutEnd));
    } else {
        None
    };

    let kind = MatchPatternKind::Range {
        start: Some(literal),
        end,
        inclusive,
    };
    Ok(Spanned::new(kind, span_since(cursor, start)))
}

/// `(a, b)`, `()`; a single pattern in parentheses is just that pattern (grouping, as in `(1 | 2)`).
fn tuple<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<MatchPattern> {
    let start = parser.cursor().span();
    let mut items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, match_pattern)?;
    if items.len() == 1
        && let Some(only) = items.pop()
    {
        return Ok(only);
    }

    let span = span_since(parser.cursor(), start);
    Ok(Spanned::new(
        MatchPatternKind::Tuple(Arr::from_vec(items)),
        span,
    ))
}

/// A literal, `true`/`false`, or a negative number (`-1`, `-1.5`, the `-` touching the number).
fn at_pattern_literal(cursor: &mut SourceCursor) -> bool {
    match cursor.kind() {
        TokenKind::Literal(_) | TokenKind::Keyword(Keyword::True | Keyword::False) => true,
        TokenKind::Symbol(Symbol::Sub) => {
            let minus = cursor.token().clone();
            let number = cursor.nth(1);
            number.touches(&minus)
                && matches!(
                    number.kind,
                    TokenKind::Literal(Literal::Uint(_) | Literal::Float(_))
                )
        }
        _ => false,
    }
}

fn pattern_literal(cursor: &mut SourceCursor) -> AbortResult<Literal> {
    if let Some((literal, _)) = fold_negative_literal(cursor)? {
        return Ok(literal);
    }

    match cursor.kind().clone() {
        TokenKind::Literal(literal) => {
            cursor.bump();
            Ok(literal)
        }
        TokenKind::Keyword(keyword @ (Keyword::True | Keyword::False)) => {
            cursor.bump();
            Ok(Literal::Bool(keyword == Keyword::True))
        }
        _ => Err(expected(cursor, "a literal")),
    }
}

fn span_since(cursor: &SourceCursor, start: Span) -> Span {
    match cursor.prev_span() {
        Some(end) => start.combine(end),
        None => start,
    }
}
