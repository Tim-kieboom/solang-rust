//! `match` (GRAMMAR 5.6): the subject, the arms, and the patterns of an arm.
//!
//! ```text
//! match      = 'match' expression '{' arm* '}'
//! arm        = pattern [ 'if' expression ] '=>' expression ( ',' | newline )
//! pattern    = alternative ( '|' alternative )*
//! alternative = '_' | IDENT | literal | range | '(' sep(pattern, ',') ')' | '(' sep(IDENT ':' [pattern], ',') ')'
//! range      = literal ( '..' | '..=' ) [ literal ]  |  ( '..' | '..=' ) literal
//! ```

use ast::{
    ExpressionId, ExpressionKind, Match, MatchArm, MatchPattern, MatchPatternKind, Mutable,
    PatternField, PatternFields, RangeKind, RestMarker, SlicePattern, Spanned,
};
use tokenizer::token::{Literal, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{collections::array::Arr, span::Span};

use crate::{
    Abort, AbortResult, ExpressionHost, FaultCursor, FaultKind, Progress, StructLiterals,
    expect_ident, expect_symbol, expected,
    expression::{fold_negative_literal, starts_expression},
    fault_here, is_discard, jump_expression, list,
};

use super::expression;

/// `match subject { arms }`, at the `match` keyword. An arm that fails is skipped (its fault is recorded),
/// so one bad arm does not hide the next one.
pub(crate) fn match_expression<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Match> {
    parser.cursor().bump_keyword(Keyword::Match);
    let subject = parser.with_struct_literals(StructLiterals::Forbidden, expression)?;
    expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;
    let arms = parser.with_struct_literals(StructLiterals::Allowed, match_arms);
    expect_symbol(parser.cursor(), Symbol::CurlyClose)?;

    Ok(Match {
        subject,
        arms: Arr::from_vec(arms),
    })
}

/// `alternative ('|' alternative)*`
pub(crate) fn match_pattern<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<MatchPattern> {
    parser.nested(|parser| {
        let start = parser.cursor().span();
        parser.cursor().eat_symbol(Symbol::Or); // a leading `|` is allowed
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
fn skip_arm(cursor: &mut FaultCursor, start: usize) {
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
        TokenKind::Keyword(Keyword::Break | Keyword::Continue) => jump_expression(parser)?.kind,
        _ => return expression(parser),
    };

    let span = span_since(parser.cursor(), start);
    Ok(parser.alloc_expression(Spanned::new(kind, span)))
}

fn alternative<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<MatchPattern> {
    let cursor = parser.cursor();
    let start = cursor.span();

    match cursor.kind().clone() {
        TokenKind::Ident(_) => name_pattern(parser, start),
        TokenKind::Symbol(Symbol::Dot) => {
            cursor.bump();
            path_pattern(parser, true, start)
        }
        TokenKind::Keyword(Keyword::Mut) | TokenKind::Symbol(Symbol::And) => {
            prefixed_pattern(parser, start)
        }
        TokenKind::Symbol(Symbol::RoundOpen) => tuple(parser),
        TokenKind::Symbol(Symbol::SquareOpen) => slice(parser),
        TokenKind::Symbol(Symbol::Range | Symbol::RangeInclusive) => {
            open_start_range(cursor, start)
        }
        _ if at_pattern_literal(cursor) => literal_or_range(cursor, start),
        _ => Err(expected(cursor, "a pattern")),
    }
}

/// A pattern that starts with a name: `_`, `n @ pattern`, a binding, or a path (`None`, `Shape.Rect`, `Some(x)`).
/// A lowercase name alone is a binding (GRAMMAR O15).
#[inline(never)]
fn name_pattern<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    start: Span,
) -> AbortResult<MatchPattern> {
    let cursor = parser.cursor();
    let TokenKind::Ident(name) = cursor.kind().clone() else {
        return Err(expected(cursor, "a pattern"));
    };

    let next = cursor.nth(1).kind.clone();
    if is_discard(&name) {
        cursor.bump();
        return Ok(Spanned::new(MatchPatternKind::Wildcard, start));
    }

    if next == TokenKind::Symbol(Symbol::At) {
        cursor.bump();
        cursor.bump();
        let pattern = Box::new(alternative(parser)?);
        let kind = MatchPatternKind::At { name, pattern };
        return Ok(Spanned::new(kind, span_since(parser.cursor(), start)));
    }

    let is_path = name.starts_with_capital()
        || matches!(next, TokenKind::Symbol(Symbol::Dot | Symbol::RoundOpen));
    if is_path {
        return path_pattern(parser, false, start);
    }

    cursor.bump();
    Ok(Spanned::new(MatchPatternKind::Binding(name), start))
}

/// `mut name`, `&pat`, `&mut pat`.
#[inline(never)]
fn prefixed_pattern<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    start: Span,
) -> AbortResult<MatchPattern> {
    let cursor = parser.cursor();
    if cursor.eat(&TokenKind::Keyword(Keyword::Mut)) {
        let name = expect_ident(parser.cursor())?;
        let kind = MatchPatternKind::MutBinding(name);
        return Ok(Spanned::new(kind, span_since(parser.cursor(), start)));
    }

    cursor.bump_symbol(Symbol::And);
    let mutable = Mutable::from_keyword(cursor.eat(&TokenKind::Keyword(Keyword::Mut)));
    let pattern = Box::new(alternative(parser)?);
    let kind = MatchPatternKind::Ref { mutable, pattern };
    Ok(Spanned::new(kind, span_since(parser.cursor(), start)))
}

/// `Name[.Name]* [(fields)]`, after the optional leading `.`: a variant, a struct or a constant.
fn path_pattern<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
    leading_dot: bool,
    start: Span,
) -> AbortResult<MatchPattern> {
    let mut segments = vec![expect_ident(parser.cursor())?];
    while parser.cursor().at_symbol(Symbol::Dot)
        && matches!(parser.cursor().nth(1).kind, TokenKind::Ident(_))
    {
        parser.cursor().bump();
        segments.push(expect_ident(parser.cursor())?);
    }

    let fields = if parser.cursor().at_symbol(Symbol::RoundOpen) {
        Some(pattern_fields(parser)?)
    } else {
        None
    };

    let kind = MatchPatternKind::Path {
        leading_dot,
        segments: Arr::from_vec(segments),
        fields,
    };
    Ok(Spanned::new(kind, span_since(parser.cursor(), start)))
}

/// `(..)`, `(a, b: 0, name:, ..)`, at the `(`.
fn pattern_fields<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<PatternFields> {
    let mut rest = false;
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
        if rest {
            return Err(fault_here(parser.cursor(), FaultKind::RestNotLast));
        }

        if parser.cursor().eat_symbol(Symbol::Range) {
            rest = true;
            return Ok(None);
        }

        let cursor = parser.cursor();
        let named = matches!(cursor.kind(), TokenKind::Ident(_))
            && cursor.nth(1).kind == TokenKind::Symbol(Symbol::Colon);
        if !named {
            return Ok(Some(PatternField {
                name: None,
                pattern: Some(match_pattern(parser)?),
            }));
        }

        let name = expect_ident(parser.cursor())?;
        parser.cursor().bump_symbol(Symbol::Colon);
        let cursor = parser.cursor();
        let bare = cursor.at_symbol(Symbol::Comma) || cursor.at_symbol(Symbol::RoundClose);
        let pattern = if bare {
            None
        } else {
            Some(match_pattern(parser)?)
        };
        Ok(Some(PatternField {
            name: Some(name),
            pattern,
        }))
    })?;

    Ok(PatternFields {
        fields: items.into_iter().flatten().collect(),
        rest: RestMarker::from_present(rest),
    })
}

/// `..5` or `..=5`, at the range operator.
fn open_start_range(cursor: &mut FaultCursor, start: Span) -> AbortResult<MatchPattern> {
    let kind =
        RangeKind::from_inclusive(cursor.bump().kind == TokenKind::Symbol(Symbol::RangeInclusive));
    let end = pattern_literal(cursor)?;
    let kind = MatchPatternKind::Range {
        start: None,
        end: Some(end),
        kind,
    };
    Ok(Spanned::new(kind, span_since(cursor, start)))
}

/// A literal, or a range that starts with one: `5`, `1..5`, `1..=5`, `1..`.
fn literal_or_range(cursor: &mut FaultCursor, start: Span) -> AbortResult<MatchPattern> {
    let literal = pattern_literal(cursor)?;
    if !(cursor.at_symbol(Symbol::Range) || cursor.at_symbol(Symbol::RangeInclusive)) {
        let kind = MatchPatternKind::Literal(literal);
        return Ok(Spanned::new(kind, span_since(cursor, start)));
    }

    let kind =
        RangeKind::from_inclusive(cursor.bump().kind == TokenKind::Symbol(Symbol::RangeInclusive));
    let end = if at_pattern_literal(cursor) {
        Some(pattern_literal(cursor)?)
    } else if kind.is_inclusive() {
        return Err(fault_here(cursor, FaultKind::InclusiveRangeWithoutEnd));
    } else {
        None
    };

    let kind = MatchPatternKind::Range {
        start: Some(literal),
        end,
        kind,
    };
    Ok(Spanned::new(kind, span_since(cursor, start)))
}

/// `[a, b]`, `[first, ..rest]`, `[.., last]`, `[]`, at the `[`.
#[inline(never)]
fn slice<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<MatchPattern> {
    let start = parser.cursor().span();
    let mut rests = 0;
    let items = list(parser, Symbol::SquareOpen, Symbol::SquareClose, |parser| {
        if !parser.cursor().eat_symbol(Symbol::Range) {
            return Ok(SlicePattern::Item(match_pattern(parser)?));
        }

        rests += 1;
        if rests > 1 {
            return Err(fault_here(parser.cursor(), FaultKind::TwoSliceRests));
        }

        let cursor = parser.cursor();
        let name = match cursor.kind().clone() {
            TokenKind::Ident(name) if cursor.touches_prev() && !is_discard(&name) => {
                cursor.bump();
                Some(name)
            }
            _ => None,
        };
        Ok(SlicePattern::Rest(name))
    })?;

    let span = span_since(parser.cursor(), start);
    Ok(Spanned::new(
        MatchPatternKind::Slice(Arr::from_vec(items)),
        span,
    ))
}

/// `(a, b)`, `()`; a single pattern in parentheses is just that pattern (grouping, as in `(1 | 2)`).
fn tuple<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<MatchPattern> {
    let start = parser.cursor().span();
    // `(id:, name: n)` starts with `IDENT ':'`: a named tuple
    let cursor = parser.cursor();
    if matches!(cursor.nth(1).kind, TokenKind::Ident(_))
        && cursor.nth(2).kind == TokenKind::Symbol(Symbol::Colon)
    {
        let fields = pattern_fields(parser)?;
        let span = span_since(parser.cursor(), start);
        return Ok(Spanned::new(MatchPatternKind::NamedTuple(fields), span));
    }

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
fn at_pattern_literal(cursor: &mut FaultCursor) -> bool {
    match cursor.kind() {
        TokenKind::Literal(_) | TokenKind::Keyword(Keyword::True | Keyword::False) => true,
        TokenKind::Symbol(Symbol::Sub) => {
            cursor.touches_nth(0, 1)
                && matches!(
                    cursor.nth(1).kind,
                    TokenKind::Literal(Literal::Uint(_) | Literal::Float(_))
                )
        }
        _ => false,
    }
}

fn pattern_literal(cursor: &mut FaultCursor) -> AbortResult<Literal> {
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

fn span_since(cursor: &FaultCursor, start: Span) -> Span {
    match cursor.prev_span() {
        Some(end) => start.combine(end),
        None => start,
    }
}
