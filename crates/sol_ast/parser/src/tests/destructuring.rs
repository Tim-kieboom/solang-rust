//! Destructuring declares (GRAMMAR 4.1 and 5.6, O117): `Wrapper(inner) := w`, `Run(result:, ..) := run()`,
//! `(id:, name: n) := person`. The printed code is the pattern as it is written.

use super::file::{assert_fault, ok};
use crate::FaultTag;

fn declare(source: &str) -> String {
    ok(&format!("f() {{\n {source}\n}}"))
}

fn printed(source: &str) -> String {
    format!("f() none {{\n    {source}\n}}")
}

#[test]
fn a_tuple_struct_or_variant_pattern_destructures() {
    assert_eq!(
        declare("Wrapper(inner) := wrapped"),
        printed("Wrapper(inner) := wrapped")
    );
    assert_eq!(
        declare("Pair(left, right) := value"),
        printed("Pair(left, right) := value")
    );
}

#[test]
fn a_binding_inside_a_pattern_may_be_mut() {
    assert_eq!(
        declare("Pair(left, mut right) := value"),
        printed("Pair(left, mut right) := value")
    );
}

#[test]
fn a_discard_inside_a_pattern_skips_a_field() {
    assert_eq!(
        declare("Pair(_, right) := value"),
        printed("Pair(_, right) := value")
    );
}

#[test]
fn patterns_nest() {
    assert_eq!(
        declare("Wrapper(Pair(a, b)) := wrapped"),
        printed("Wrapper(Pair(a, b)) := wrapped")
    );
    assert_eq!(
        declare("Wrapper((a, b)) := wrapped"),
        printed("Wrapper((a, b)) := wrapped")
    );
    assert_eq!(
        declare("(Wrapper(inner), mut count) := pair"),
        printed("(Wrapper(inner), mut count) := pair")
    );
}

#[test]
fn a_pattern_may_end_with_rest() {
    assert_eq!(
        declare("Triple(first, ..) := value"),
        printed("Triple(first, ..) := value")
    );
}

#[test]
fn a_struct_pattern_destructures_by_field_name() {
    assert_eq!(
        declare("Run(result:, faults:) := run(source)"),
        printed("Run(result:, faults:) := run(source)")
    );
}

#[test]
fn a_struct_pattern_may_rename_a_field_and_skip_the_rest() {
    assert_eq!(
        declare("Run(result:, faults: found, ..) := run(source)"),
        printed("Run(result:, faults: found, ..) := run(source)")
    );
    // review P5: `..` alone after a bare `name:`
    assert_eq!(
        declare("Run(result:, ..) := run()"),
        printed("Run(result:, ..) := run()")
    );
}

#[test]
fn a_struct_pattern_takes_generics() {
    assert_eq!(
        declare("Wrapper<int>(inner:) := wrapped"),
        printed("Wrapper<int>(inner:) := wrapped")
    );
}

#[test]
fn a_named_tuple_pattern_destructures() {
    assert_eq!(
        declare("(id:, name: n) := person"),
        printed("(id:, name: n) := person")
    );
    assert_eq!(
        declare("(id:, ..) := person"),
        printed("(id:, ..) := person")
    );
}

#[test]
fn a_leading_brace_is_a_block_not_a_pattern() {
    // review P5, GRAMMAR 6 rule 7: the old `{a, b} := t` named tuple pattern is gone
    assert_fault("f() {\n {a, b} := t\n}", FaultTag::ExpectedStatementEnd);
    assert_fault(
        "f() {\n Run{result} := t\n}",
        FaultTag::DeclareTargetNotPattern,
    );
}

#[test]
fn a_positional_field_in_a_named_tuple_is_a_fault() {
    assert_fault(
        "f() {\n (id:, n) := person\n}",
        FaultTag::PositionalAfterNamed,
    );
}

#[test]
fn a_tuple_pattern_still_destructures() {
    assert_eq!(declare("(a, mut b) := pair"), printed("(a, mut b) := pair"));
}

#[test]
fn a_for_loop_takes_the_same_patterns() {
    assert_eq!(
        ok("f() {\n for Wrapper(inner) in list {}\n}"),
        "f() none {\n    for Wrapper(inner) in list {}\n}"
    );
    assert_eq!(
        ok("f() {\n for Run(result:, ..) in runs {}\n}"),
        "f() none {\n    for Run(result:, ..) in runs {}\n}"
    );
}

#[test]
fn a_lowercase_name_before_parentheses_is_a_variable_with_a_tuple_type() {
    // rule 5 of the statement start: lowercase is a typed declare, uppercase a destructure
    assert_eq!(
        declare("pair (int, int) := value"),
        printed("pair (int, int) := value")
    );
}

#[test]
fn a_destructuring_declare_needs_a_value() {
    assert_fault("f() {\n Wrapper(inner) :=\n}", FaultTag::ExpectedExactToken);
}

#[test]
fn an_empty_pattern_is_a_fault() {
    // a pattern with no fields has nothing to destructure
    assert_fault(
        "f() {\n Wrapper() := wrapped\n}",
        FaultTag::EmptyConstructorPattern,
    );
}
