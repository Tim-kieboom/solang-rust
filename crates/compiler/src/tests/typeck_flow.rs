//! Typing of `if`, loops, `break` values, `never` and `match` on literals (GRAMMAR 3, 5.4, 5.5, 5.6, 5.17).

use typeck::TypeFaultTag::{
    self, FloatToInt, LiteralOutOfRange, MismatchedTypes, MutBindingInRefMode, NonExhaustiveMatch,
    NotYetSupported,
};

use super::typeck_items::typed_bodies;

/// `source` types without faults and its bodies hold every one of `expected`.
fn assert_bodies(source: &str, expected: &[&str]) {
    let (text, tags) = typed_bodies(source);
    assert!(tags.is_empty(), "{tags:?}\n{source}\n{text}");
    for part in expected {
        assert!(text.contains(part), "missing `{part}` in:\n{text}");
    }
}

/// The type faults of `source` are exactly `expected`.
fn assert_faults(source: &str, expected: &[TypeFaultTag]) {
    let (text, tags) = typed_bodies(source);
    assert_eq!(tags, expected, "{source}\n{text}");
}

#[test]
fn an_if_has_the_type_of_its_branches() {
    assert_bodies(
        "f(c bool) {\n    x := if c { 1 } else { 2 }\n    y u8 := if c { 3 } else if c { 4 } else { 5 }\n}",
        &[
            "x int := if c {",
            "1int",
            "y u8 := if c {",
            "3u8",
            "4u8",
            "5u8",
        ],
    );
}

#[test]
fn a_condition_is_a_bool() {
    assert_faults("f(a int) { if a {} }", &[MismatchedTypes]);
    assert_faults("f(a int) { for a {} }", &[MismatchedTypes]);
}

#[test]
fn the_branches_of_an_if_have_one_type() {
    assert_faults(
        "f(c bool) { x := if c { 1 } else { true } }",
        &[MismatchedTypes],
    );
    assert_faults(
        "f(c bool) { x := if c { 1 } else { 2.0 } }",
        &[MismatchedTypes],
    );
    assert_faults(
        "f(c bool, n int) { x := if c { n } else { 2.0 } }",
        &[FloatToInt],
    );
}

#[test]
fn an_if_without_else_is_none() {
    assert_bodies("f(c bool) { x none := if c {} }", &["x none := if c {}"]);
    assert_faults("f(c bool) { if c { 1 } }", &[MismatchedTypes]);
    assert_faults("f(c bool) { if c { 1; } }", &[]);
}

#[test]
fn a_branch_that_never_ends_takes_the_type_of_the_other() {
    assert_bodies(
        "f(c bool) int {\n    x := if c { return 1 } else { 2 }\n    x\n}",
        &["x int := if c {"],
    );
    assert_bodies("f(c bool) int { if c { return 1 } else { return 2 } }", &[]);
}

#[test]
fn a_loop_without_a_break_never_ends() {
    assert_bodies("f() int { for {} }\ng() int { for { return 1 } }", &[]);
    assert_faults("f() int { for { break } }", &[MismatchedTypes]);
}

#[test]
fn a_loop_has_the_type_of_its_break_values() {
    assert_bodies(
        "f(c bool) u8 {\n    x := for {\n        if c { break 1 }\n        break 2\n    }\n    x\n}",
        &["x u8 := for {", "break 1u8", "break 2u8"],
    );
    assert_faults(
        "f() { x := for {\n        if true { break 1 }\n        break true\n    } }",
        &[MismatchedTypes],
    );
}

#[test]
fn a_loop_with_a_condition_is_none() {
    assert_bodies(
        "f() {\n    mut i := 0\n    for i < 3 { i += 1 }\n}",
        &["i < 3int", "i += 1int", "break"],
    );
    assert_faults("f(c bool) { for c { break 1 } }", &[MismatchedTypes]);
}

#[test]
fn a_label_names_the_loop_a_break_or_continue_leaves() {
    assert_bodies(
        "f() int {\n    'outer: for {\n        for { break 'outer 5 }\n    }\n}",
        &["'outer: for {", "break 'outer 5int"],
    );
    assert_bodies(
        "f(c bool) {\n    'outer: for c {\n        for { continue 'outer }\n    }\n}",
        &["continue 'outer"],
    );
}

#[test]
fn a_loop_over_items_is_not_yet_supported_once() {
    assert_faults("f(a [2]int) { for x in a { _ := x } }", &[NotYetSupported]);
}

#[test]
fn a_match_on_literals_has_the_type_of_its_arms() {
    assert_bodies(
        "f(n u8) {\n    s := match n {\n        0 => \"zero\",\n        1 | 2 => \"few\",\n        x @ 3..=9 => \"some\",\n        _ => \"many\",\n    }\n}",
        &[
            "s &str := match n {",
            "0u8 => \"zero\",",
            "1u8 | 2u8 => \"few\",",
            "x @ 3u8..=9u8 => \"some\",",
            "_ => \"many\",",
        ],
    );
}

#[test]
fn an_arm_may_bind_the_value_and_guard_on_it() {
    assert_bodies(
        "f(n int) int => match n { 0 => 0, k if k < 0 => -1, k => k }",
        &["k if k < 0int => -1int,", "k => k,"],
    );
    assert_faults(
        "f(n int) { match n { k if k => {}, _ => {} } }",
        &[MismatchedTypes],
    );
}

#[test]
fn a_pattern_has_the_type_of_the_value_it_tests() {
    assert_faults(
        "f(n int) { match n { true => {}, _ => {} } }",
        &[MismatchedTypes],
    );
    assert_faults("f(n int) { match n { 1.5 => {}, _ => {} } }", &[FloatToInt]);
    assert_faults(
        "f(n u8) { match n { 300 => {}, _ => {} } }",
        &[LiteralOutOfRange],
    );
    assert_faults(
        "f(n int) { x := match n { 0 => 1, _ => true } }",
        &[MismatchedTypes],
    );
}

#[test]
fn a_match_covers_every_value() {
    assert_faults("f(n int) { match n { 0 => {} } }", &[NonExhaustiveMatch]);
    assert_faults(
        "f(n int) { match n { x if x > 0 => {} } }",
        &[NonExhaustiveMatch],
    );
    assert_faults(
        "f(c bool) { match c { true => {} } }",
        &[NonExhaustiveMatch],
    );
    assert_faults(
        "f(s &str) { match s { \"a\" => {} } }",
        &[NonExhaustiveMatch],
    );
    assert_faults(
        "f(n u8) { match n { 0..=127 => {}, 129..=255 => {} } }",
        &[NonExhaustiveMatch],
    );
    assert_bodies("f(c bool) { match c { true => {}, false => {} } }", &[]);
    assert_bodies("f(n u8) { match n { 0..128 => {}, 128..=255 => {} } }", &[]);
    assert_bodies("f(n i8) { match n { -128..=0 => {}, 1..=127 => {} } }", &[]);
    assert_bodies("f(s &str) int => match s { \"a\" => 1, _ => 2 }", &[]);
}

#[test]
fn a_name_bound_through_a_reference_is_a_reference() {
    assert_bodies(
        "f(n &u8) {\n    match n {\n        0 => {},\n        k => { x := k }\n    }\n}",
        &["x &u8 := k"],
    );
    assert_faults(
        "f(n &int) { match n { mut k => {} } }",
        &[MutBindingInRefMode],
    );
}

#[test]
fn a_variant_pattern_needs_a_value_of_the_enum() {
    assert_faults(
        "f(x int) { match x { Some(v) => { _ := v }, _ => {} } }",
        &[MismatchedTypes],
    );
}

#[test]
fn a_question_mark_is_not_yet_supported_once() {
    assert_faults("f(a int) { _ := a? }", &[NotYetSupported]);
}

/// `testSolang/sol` writes `for .. { this.bump() }` with a `bump` that returns a value.
#[test]
fn the_value_of_a_loop_body_is_dropped() {
    assert_bodies(
        "one() int => 1\nf(c bool) {\n    for c { one() }\n    for {\n        if c { break }\n        one()\n    }\n}",
        &["one()"],
    );
}
