use crate::FaultTag;
use crate::HasCursor;
use crate::expression::match_expression::*;
use crate::support::Abort;
use crate::tests::{Run, run, show, show_match_pattern};
use tokenizer::token::{TokenKind, keyword::Keyword};

struct Outcome {
    shown: String,
    faults: Vec<FaultTag>,
    left: String,
}

fn parse(source: &str) -> Outcome {
    let Run {
        result,
        faults,
        left,
    } = run(source, |parser| {
        if !parser.cursor().at(&TokenKind::Keyword(Keyword::Match)) {
            return Err(Abort);
        }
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
        faults: faults.iter().map(|fault| fault.kind.tag()).collect(),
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
    assert_eq!(
        outcome.faults,
        [FaultTag::ExpectedExactToken],
        "{:?}",
        outcome.faults
    );
    assert!(outcome.shown.contains("[1 => a]"));
    assert!(outcome.shown.contains("[2 => c]"));
    assert_eq!(outcome.left, "");

    let outcome = parse("match x {\n 1 => a\n + => b\n 2 => c\n}");
    assert_eq!(
        outcome.faults,
        [FaultTag::ExpectedExactToken],
        "{:?}",
        outcome.faults
    );
    assert_eq!(outcome.shown, "x [1 => a] [2 => c]");
}

#[test]
fn a_missing_arrow_or_body_is_a_fault() {
    let outcome = parse("match x { 1 a }");
    assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken]);
    assert_eq!(outcome.shown, "x");

    let outcome = parse("match x { 1 => }");
    assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken]);
    assert_eq!(outcome.shown, "x");
}

#[test]
fn two_arms_on_one_line_need_a_comma() {
    let outcome = parse("match x { 1 => a 2 => b }");
    assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
    assert!(outcome.faults[0] == FaultTag::ExpectedMatchArmEnd);
}

#[test]
fn range_errors() {
    let outcome = parse("match x { 1..= => a }");
    assert_eq!(outcome.faults.len(), 1, "{:?}", outcome.faults);
    assert!(outcome.faults[0] == FaultTag::InclusiveRangeWithoutEnd);

    let outcome = parse("match x { ..a => a }");
    assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken]);
    let outcome = parse("match x { - => a }");
    assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken]);
    // a `-` that does not touch the number is not a negative literal
    let outcome = parse("match x { - 1 => a }");
    assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken]);
}

#[test]
fn empty_arms_are_faults() {
    let outcome = parse("match x { , 1 => a }");
    assert_eq!(outcome.faults.len(), 1);
    assert!(outcome.faults[0] == FaultTag::EmptyMatchArm);
    assert_eq!(outcome.shown, "x [1 => a]");
}

#[test]
fn an_integer_out_of_range_is_a_fault() {
    let outcome = parse("match x { -18446744073709551615 => a, 1 => b }");
    assert_eq!(
        outcome.faults,
        [FaultTag::LiteralOutOfRange],
        "{:?}",
        outcome.faults
    );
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
        assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken], "{source}");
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
    assert!(outcome.faults.contains(&FaultTag::NestedTooDeeply));
}

#[test]
fn variant_and_struct_patterns() {
    let cases = [
        ".Empty",
        ".Circle(r)",
        ".Rect(w:, h:)",
        ".Rect(w: 0, ..)",
        ".Field(..)",
        "Shape.Rect(w:, ..)",
        "None",
        "Some(x)",
        "Run(result:, faults:, ..)",
        ".Symbol(.Plus | .Minus)",
        ".Let(name:, value:)",
        "(id:, name: n)",
        "(id:, ..)",
        "(x:, y: 0)",
    ];
    for case in cases {
        assert_eq!(
            ok(&format!("match x {{ {case} => a }}")),
            format!("x [{case} => a]")
        );
    }
}

#[test]
fn binding_at_reference_and_mut_patterns() {
    assert_eq!(ok("match n { x @ 3..=9 => a }"), "n [x @ 3..=9 => a]");
    assert_eq!(ok("match n { x @ (1 | 2) => a }"), "n [x @ 1 | 2 => a]");
    assert_eq!(
        ok("match o { &Some(n) => n, &None => 0 }"),
        "o [&Some(n) => n] [&None => 0]"
    );
    assert_eq!(ok("match o { &mut x => x }"), "o [&mut x => x]");
    assert_eq!(ok("match o { Some(mut n) => n }"), "o [Some(mut n) => n]");
    assert_eq!(ok("match o { | .A | .B => 1 }"), "o [.A | .B => 1]");
}

#[test]
fn a_rest_pattern_must_be_last() {
    let outcome = parse("match x { .A(.., b) => 1 }");
    assert!(
        outcome.faults.contains(&FaultTag::RestNotLast),
        "{:?}",
        outcome.faults
    );
}

#[test]
fn slice_patterns() {
    for case in [
        "[]",
        "[a, b]",
        "[first, ..rest]",
        "[.., last]",
        "[a, .., b]",
        "[.Some(x), _]",
    ] {
        assert_eq!(
            ok(&format!("match x {{ {case} => a }}")),
            format!("x [{case} => a]")
        );
    }
    let outcome = parse("match x { [.., a, ..] => 1 }");
    assert!(
        outcome.faults.contains(&FaultTag::TwoSliceRests),
        "{:?}",
        outcome.faults
    );
}
