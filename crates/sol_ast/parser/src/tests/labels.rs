//! Loop labels and labeled blocks (GRAMMAR 5.17 and 5.37): the `'name` token before `for` or `{`.

use super::file::{assert_fault, faults_of, ok};

#[test]
fn a_loop_can_be_labeled() {
    assert_eq!(
        ok("f() { 'a: for { break 'a } }"),
        "f() none {\n    'a: for {\n        break 'a\n    }\n}"
    );
    assert_eq!(
        ok("f() { 'rows: for row in rows { } }"),
        "f() none {\n    'rows: for row in rows {}\n}"
    );
    assert_eq!(
        ok("f() { 'w: for running { } }"),
        "f() none {\n    'w: for running {}\n}"
    );
}

#[test]
fn break_and_continue_name_a_label() {
    assert_eq!(
        ok("f() { 'outer: for row in rows { for cell in row { if cell == 0 { continue 'outer } } } }"),
        "f() none {\n    'outer: for row in rows {\n        for cell in row {\n            if cell == 0 {\n                continue 'outer\n            }\n        }\n    }\n}"
    );
}

#[test]
fn break_carries_an_optional_value_after_the_label() {
    assert_eq!(
        ok("f() { 'a: for { break 'a 1 } }"),
        "f() none {\n    'a: for {\n        break 'a 1\n    }\n}"
    );
    assert_eq!(
        ok("f() { for { break 1 } }"),
        "f() none {\n    for {\n        break 1\n    }\n}"
    );
}

#[test]
fn break_and_continue_without_a_label_stay_as_before() {
    assert_eq!(ok("f() { for { break } }"), "f() none {\n    for {\n        break\n    }\n}");
    assert_eq!(ok("f() { for { continue } }"), "f() none {\n    for {\n        continue\n    }\n}");
}

#[test]
fn a_block_can_be_labeled() {
    assert_eq!(
        ok("f() { 'a: { break 'a 1 } }"),
        "f() none {\n    'a: {\n        break 'a 1\n    }\n}"
    );
}

#[test]
fn a_labeled_block_is_an_expression() {
    assert_eq!(
        ok("f() { x := 'a: { 1 } }"),
        "f() none {\n    x := 'a: {\n        1\n    }\n}"
    );
}

#[test]
fn a_match_arm_may_break_with_a_label() {
    assert_eq!(
        ok("f() { 'a: for { match x { 0 => break 'a, _ => continue 'a } } }"),
        "f() none {\n    'a: for {\n        match x {\n            0 => break 'a,\n            _ => continue 'a,\n        }\n    }\n}"
    );
}

#[test]
fn a_label_needs_a_colon_and_a_target() {
    assert!(!faults_of("f() { 'a for { } }").is_empty());
    assert!(!faults_of("f() { 'a: }").is_empty());
}

#[test]
fn a_label_only_goes_before_a_loop_or_a_block() {
    assert_fault("f() { 'a: x := 1 }", "LabelOnNonLoop");
    assert_fault("f() { 'a: 5 }", "LabelOnNonLoop");
    assert_fault("f() { 'a: if x { } }", "LabelOnNonLoop");
}

#[test]
fn break_takes_a_label_but_not_a_char_that_looks_like_one() {
    assert_eq!(
        ok("f() { for { break 'a' } }"),
        "f() none {\n    for {\n        break 'a'\n    }\n}"
    );
}

#[test]
fn a_label_cannot_be_reused_by_a_nested_loop() {
    assert_fault("f() { 'a: for x in xs { 'a: for y in ys { } } }", "ShadowedLabel");
}

#[test]
fn a_break_must_name_a_label_that_exists() {
    assert_fault("f() { for x in xs { break 'missing } }", "UnknownLabel");
    assert_fault("f() { 'a: for { } \n for { continue 'a } }", "UnknownLabel");
}
