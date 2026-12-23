//! A fault or an expression points at the construct, not at the token after it (review, Minor).

use crate::FaultTag;
use ast::{AstContext, ExpressionKind, Language};
use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, Span},
};

use crate::{ParseOutcome, parse_file_as};

struct Run {
    faults: Vec<(FaultTag, Span)>,
    expressions: Vec<(ExpressionKind, Span)>,
}

fn run(source: &str) -> Run {
    let mut context = AstContext::new();
    let crate_id = context.root();
    let mut factory = SharedStrFactory::new();
    let ParseOutcome { faults, .. } = parse_file_as(
        Language::Sol,
        source.as_bytes(),
        FileId::ERROR,
        crate_id,
        &mut context,
        &mut factory,
    )
    .expect("parses");

    let krate = context.root_crate();
    Run {
        faults: faults
            .iter()
            .map(|fault| (fault.kind.tag(), fault.span))
            .collect(),
        expressions: krate
            .expressions()
            .iter()
            .map(|(_, expression)| (expression.kind.clone(), expression.span))
            .collect(),
    }
}

fn expression(run: &Run, wanted: impl Fn(&ExpressionKind) -> bool) -> Span {
    let found: Vec<_> = run
        .expressions
        .iter()
        .filter(|(kind, _)| wanted(kind))
        .collect();
    assert_eq!(found.len(), 1, "{:?}", run.expressions);
    found[0].1
}

#[test]
fn a_break_with_a_value_covers_the_value() {
    let source = "f() { for { break 5 } }";
    let run = run(source);

    let jump = expression(&run, |kind| matches!(kind, ExpressionKind::Break { .. }));
    let value = expression(&run, |kind| matches!(kind, ExpressionKind::Literal(_)));

    assert_eq!(jump.start.offset, source.find("break").unwrap());
    assert_eq!(jump.end, value.end);
}

#[test]
fn a_labeled_loop_starts_at_its_label() {
    let source = "f() { 'a: for { break 'a } }";
    let run = run(source);

    let looper = expression(&run, |kind| matches!(kind, ExpressionKind::For(_)));

    assert_eq!(looper.start.offset, source.find("'a:").unwrap());
}

#[test]
fn empty_generic_parameters_are_reported_at_the_angle_brackets() {
    let source = "f<>() {}";
    let run = run(source);

    let (tag, span) = run.faults[0];
    assert_eq!(tag, FaultTag::EmptyGenericParameters);
    assert_eq!(span.start.offset, source.find('<').unwrap());
}

#[test]
fn a_misplaced_this_is_reported_at_the_this() {
    let source = "f(a int, this) {}";
    let run = run(source);

    let (tag, span) = run.faults[0];
    assert_eq!(tag, FaultTag::ThisNotFirstParameter);
    assert_eq!(span.start.offset, source.find("this").unwrap());
}
