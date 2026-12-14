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
    ExpressionId, ExpressionKind, Fault, FaultKind, Match, MatchArm, MatchPattern, MatchPatternKind,
    Spanned,
};
use tokenizer::{
    Cursor,
    token::{Literal, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::{collections::array::Arr, span::Span};

use crate::{
    Abort, AbortResult, ExpressionHost, Progress, expect_symbol, expected, expression, fault_here,
    helpers::expression::{fold_negative_literal, starts_expression}, list,
};

type SourceCursor<'source, 'sinks> = Cursor<'source, 'sinks, Fault>;

/// `match subject { arms }`, at the `match` keyword. An arm that fails is skipped (its fault is recorded),
/// so one bad arm does not hide the next one.
pub fn match_expression<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Match> {
    parser.cursor().bump(); // `match`
    let subject = parser.with_struct_literals(false, expression)?;
    expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;
    let arms = parser.with_struct_literals(true, match_arms);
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
                TokenKind::Keyword(Keyword::Break) => ExpressionKind::Break,
                _ => ExpressionKind::Continue,
            }
        }
        _ => return expression(parser),
    };

    let span = span_since(parser.cursor(), start);
    Ok(parser.alloc_expression(Spanned::new(kind, span)))
}

/// `alternative ('|' alternative)*`
pub fn match_pattern<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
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
            let kind = if name.as_str() == "_" {
                MatchPatternKind::Wildcard
            } else {
                MatchPatternKind::Binding(name)
            };
            Ok(Spanned::new(kind, start))
        }
        TokenKind::Symbol(Symbol::RoundOpen) => tuple(parser),
        TokenKind::Symbol(Symbol::Range | Symbol::RangeInclusive) => {
            // `..5`, `..=5`
            let inclusive = cursor.bump().kind == TokenKind::Symbol(Symbol::RangeInclusive);
            let end = pattern_literal(cursor)?;
            let kind = MatchPatternKind::Range {
                start: None,
                end: Some(end),
                inclusive,
            };
            Ok(Spanned::new(kind, span_since(cursor, start)))
        }
        _ if at_pattern_literal(cursor) => {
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
        _ => Err(expected(cursor, "a pattern")),
    }
}

/// `(a, b)`, `()`; a single pattern in parentheses is just that pattern (grouping, as in `(1 | 2)`).
fn tuple<'source, 'sinks, P: ExpressionHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<MatchPattern> {
    let start = parser.cursor().span();
    let mut items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, match_pattern)?;
    if items.len() == 1 {
        if let Some(only) = items.pop() {
            return Ok(only);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::testing::{Run, run, show, show_match_pattern};

    struct Outcome {
        shown: String,
        faults: Vec<String>,
        left: String,
    }

    fn parse(source: &str) -> Outcome {
        let Run {
            result,
            faults,
            left,
        } = run(source, |parser| {
            match_expression(parser).map(|node| {
                let mut parts = vec![show(&parser.exprs, node.subject)];
                for arm in node.arms.iter() {
                    let guard = match arm.guard {
                        Some(guard) => format!(" if {}", show(&parser.exprs, guard)),
                        None => String::new(),
                    };
                    parts.push(format!(
                        "[{}{guard} => {}]",
                        show_match_pattern(&arm.pattern),
                        show(&parser.exprs, arm.body)
                    ));
                }
                parts.join(" ")
            })
        });
        Outcome {
            shown: result.unwrap_or_else(|_| "<abort>".to_string()),
            faults: faults.iter().map(|fault| fault.kind.to_string()).collect(),
            left,
        }
    }

    fn ok(source: &str) -> String {
        let outcome = parse(source);
        assert!(outcome.faults.is_empty(), "{source}: {:?}", outcome.faults);
        assert_eq!(outcome.left, "", "{source}");
        outcome.shown
    }

    #[test]
    fn arms() {
        assert_eq!(ok("match x { }"), "x");
        assert_eq!(ok("match x { 1 => a }"), "x [1 => a]");
        assert_eq!(ok("match x { 1 => a, 2 => b }"), "x [1 => a] [2 => b]");
        assert_eq!(ok("match x { 1 => a, 2 => b, }"), "x [1 => a] [2 => b]");
        assert_eq!(ok("match x {\n 1 => a\n 2 => b\n}"), "x [1 => a] [2 => b]");
        assert_eq!(
            ok("match x {\n 1 => a,\n 2 => b,\n}"),
            "x [1 => a] [2 => b]"
        );
        assert_eq!(ok("match a + b { _ => c }"), "(+ a b) [_ => c]");
        assert_eq!(ok("match f(x) { n => n + 1 }"), "(call f x) [n => (+ n 1)]");
    }

    #[test]
    fn guards() {
        assert_eq!(
            ok("match x { n if n > 5 => a, _ => b }"),
            "x [n if (> n 5) => a] [_ => b]"
        );
        assert_eq!(ok("match x { 1 if ok => a }"), "x [1 if ok => a]");
    }

    #[test]
    fn literal_patterns() {
        assert_eq!(ok("match x { 1 => a }"), "x [1 => a]");
        assert_eq!(ok("match x { -1 => a }"), "x [-1 => a]");
        assert_eq!(ok("match x { -1.5 => a }"), "x [-1.5 => a]");
        assert_eq!(
            ok("match x { true => a, false => b }"),
            "x [true => a] [false => b]"
        );
        assert_eq!(ok("match x { 'a' => a }"), "x ['a' => a]");
        assert_eq!(ok("match x { \"s\" => a }"), "x [str => a]");
    }

    #[test]
    fn range_patterns() {
        assert_eq!(ok("match x { 1..5 => a }"), "x [1..5 => a]");
        assert_eq!(ok("match x { 1..=5 => a }"), "x [1..=5 => a]");
        assert_eq!(ok("match x { ..5 => a }"), "x [..5 => a]");
        assert_eq!(ok("match x { ..=5 => a }"), "x [..=5 => a]");
        assert_eq!(ok("match x { 5.. => a }"), "x [5.. => a]");
        assert_eq!(ok("match x { -5..-1 => a }"), "x [-5..-1 => a]");
        assert_eq!(ok("match x { 'a'..='z' => a }"), "x ['a'..='z' => a]");
    }

    #[test]
    fn or_and_tuple_patterns() {
        assert_eq!(ok("match x { 1 | 2 | 3 => a }"), "x [1 | 2 | 3 => a]");
        assert_eq!(ok("match x { 1..3 | 7 => a }"), "x [1..3 | 7 => a]");
        assert_eq!(ok("match x { (a, 1) => a }"), "x [(a, 1) => a]");
        assert_eq!(ok("match x { (_, (a, b)) => a }"), "x [(_, (a, b)) => a]");
        assert_eq!(ok("match x { () => a }"), "x [() => a]");
        // a single pattern in parentheses is only grouping
        assert_eq!(ok("match x { (1 | 2) => a }"), "x [1 | 2 => a]");
        assert_eq!(ok("match x { (a) => a }"), "x [a => a]");
        assert_eq!(
            ok("match x { (1, 2) | (3, 4) => a }"),
            "x [(1, 2) | (3, 4) => a]"
        );
    }

    #[test]
    fn a_pattern_is_a_binding_unless_it_is_an_underscore() {
        assert_eq!(ok("match x { n => n }"), "x [n => n]");
        assert_eq!(ok("match x { _ => 1 }"), "x [_ => 1]");
    }

    #[test]
    fn a_range_body_is_an_expression() {
        assert_eq!(
            ok("match x { 1 => 0..3, _ => a }"),
            "x [1 => (.. 0 3)] [_ => a]"
        );
    }

    #[test]
    fn pattern_errors_are_one_fault_and_the_other_arms_survive() {
        let outcome = parse("match x { 1 => a, ) => b, 2 => c }");
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
        assert!(outcome.shown.contains("[1 => a]"));
        assert!(outcome.shown.contains("[2 => c]"));
        assert_eq!(outcome.left, "");

        let outcome = parse("match x {\n 1 => a\n + => b\n 2 => c\n}");
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
        assert_eq!(outcome.shown, "x [1 => a] [2 => c]");
    }

    #[test]
    fn a_missing_arrow_or_body_is_a_fault() {
        let outcome = parse("match x { 1 a }");
        assert_eq!(outcome.faults.len(), 1);
        assert_eq!(outcome.shown, "x");

        let outcome = parse("match x { 1 => }");
        assert_eq!(outcome.faults.len(), 1);
        assert_eq!(outcome.shown, "x");
    }

    #[test]
    fn two_arms_on_one_line_need_a_comma() {
        let outcome = parse("match x { 1 => a 2 => b }");
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
        assert!(outcome.faults[0].contains("`,` or a newline"));
    }

    #[test]
    fn range_errors() {
        let outcome = parse("match x { 1..= => a }");
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
        assert!(outcome.faults[0].contains("needs an end"));

        let outcome = parse("match x { ..a => a }");
        assert_eq!(outcome.faults.len(), 1);
        let outcome = parse("match x { - => a }");
        assert_eq!(outcome.faults.len(), 1);
        // a `-` that does not touch the number is not a negative literal
        let outcome = parse("match x { - 1 => a }");
        assert_eq!(outcome.faults.len(), 1);
    }

    #[test]
    fn empty_arms_are_faults() {
        let outcome = parse("match x { , 1 => a }");
        assert_eq!(outcome.faults.len(), 1);
        assert!(outcome.faults[0].contains("cannot be empty"));
        assert_eq!(outcome.shown, "x [1 => a]");
    }

    #[test]
    fn an_integer_out_of_range_is_a_fault() {
        let outcome = parse("match x { -18446744073709551615 => a, 1 => b }");
        assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
        assert!(outcome.shown.contains("[1 => b]"));
    }

    #[test]
    fn match_needs_a_subject_and_braces() {
        for source in [
            "match",
            "match {",
            "match x",
            "match x {",
            "match x { 1 => a",
        ] {
            let outcome = parse(source);
            assert_eq!(outcome.shown, "<abort>", "{source}");
            assert!(!outcome.faults.is_empty(), "{source}");
        }
    }

    #[test]
    fn every_prefix_terminates() {
        let source = "match f(x) {\n 1 | 2 if ok => a,\n (a, -1..=5) => b\n ..3 => c,\n 'a'..'z' => d\n _ => e,\n}";
        for end in 0..=source.len() {
            let _ = parse(&source[..end]);
        }

        for source in [
            "match x { , , , }",
            "match x { | | }",
            "match x { (( }",
            "match x { .. }",
            "match x { 1.. 2.. }",
        ] {
            let _ = parse(source);
        }
    }

    #[test]
    fn nesting_is_limited() {
        let source = format!(
            "match x {{ {}1{} => a }}",
            "(".repeat(3000),
            ")".repeat(3000)
        );
        let outcome = parse(&source);
        assert!(
            outcome
                .faults
                .iter()
                .any(|fault| fault.contains("nested too deeply"))
        );
    }
}
