//! Lowering of functions declared inside a body (GRAMMAR 4.5): they are hoisted in their block and may not read
//! the locals around them.

use lowering::LowerFaultTag;

use super::lower::{assert_faults, lowered};

fn assert_prints(source: &str, expected: &[&str]) {
    let (text, tags) = lowered(source);
    assert!(tags.is_empty(), "{tags:?}\n{source}\n{text}");
    for part in expected {
        assert!(text.contains(part), "missing `{part}` in:\n{text}");
    }
}

#[test]
fn a_nested_function_is_lowered_inside_its_block() {
    assert_prints(
        "outer() int {\n    inner(x int) int => x * 2\n    inner(21)\n}",
        &["inner(x int) int => {", "x * 2", "inner(21)"],
    );
}

#[test]
fn a_nested_function_is_visible_in_its_whole_block() {
    assert_prints(
        "outer() int {\n    first := later()\n    later() int => 1\n    first\n}",
        &["first := later()"],
    );
}

#[test]
fn nested_functions_call_themselves_and_each_other() {
    assert_prints(
        "outer(n int) {\n    even(n int) bool => if n == 0 {true} else {odd(n - 1)}\n    odd(n int) bool => if n == 0 {false} else {even(n - 1)}\n    even(n)\n}",
        &["odd(n - 1)", "even(n - 1)"],
    );
}

#[test]
fn a_parameter_of_a_nested_function_hides_the_outer_name() {
    assert_prints(
        "call(name int) {\n    check(name int) int => name\n    check(name)\n}",
        &["check(name int) int => {"],
    );
}

#[test]
fn a_closure_in_a_nested_function_captures_its_parameters() {
    assert_prints(
        "outer() {\n    inner(x int) {\n        add := Fn{y => x + y}\n    }\n}",
        &["x + y"],
    );
}

#[test]
fn a_nested_function_does_not_read_the_locals_around_it() {
    assert_faults(
        "outer() {\n    n := 1\n    inner() int => n\n}",
        &[LowerFaultTag::LocalFromOuterFunction],
    );
    assert_faults(
        "outer(n int) {\n    inner() {\n        f := Fn{=> n}\n    }\n}",
        &[LowerFaultTag::LocalFromOuterFunction],
    );
}

#[test]
fn a_nested_function_is_not_visible_outside_its_block() {
    assert_faults(
        "outer() {\n    {\n        inner() {}\n    }\n    inner()\n}",
        &[LowerFaultTag::UnknownName],
    );
}

#[test]
fn a_nested_function_shares_its_scope_with_the_locals() {
    assert_faults(
        "outer() {\n    inner() {}\n    inner := 1\n}",
        &[LowerFaultTag::ShadowedName],
    );
    assert_faults(
        "outer() {\n    inner() {}\n    inner() {}\n}",
        &[LowerFaultTag::ShadowedName],
    );
}

#[test]
fn a_nested_function_has_its_own_generics() {
    assert_prints(
        "outer() {\n    inner<T>(x T) T => x\n    inner(1)\n}",
        &["inner<T>(x T) T => {"],
    );
}

#[test]
fn the_generics_of_a_nested_function_are_not_those_of_the_function_around_it() {
    assert_prints(
        "trait Mark {}\nouter<T>(a T) {\n    first<U: Mark>(x U) U => x\n    second<V>(y V) V => y\n}",
        &[
            "outer<T>(a T)",
            "first<U: Mark>(x U) U => {",
            "second<V>(y V) V => {",
        ],
    );
}

#[test]
fn a_body_inside_a_generic_nested_function_sees_its_generics() {
    assert_prints(
        "outer<T>() {\n    inner<U>(x U) {\n        f := Fn{y U => y}\n        deeper<W>(a W) W => a\n    }\n}",
        &["y U", "deeper<W>(a W) W => {"],
    );
}

#[test]
fn a_nested_function_does_not_see_the_generics_around_it() {
    assert_faults(
        "outer<T>() {\n    inner(x T) {}\n}",
        &[LowerFaultTag::UnknownName],
    );
    assert_faults(
        "outer() {\n    inner<T>(x T) {\n        deeper(y T) {}\n    }\n}",
        &[LowerFaultTag::UnknownName],
    );
}
