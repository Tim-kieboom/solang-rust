//! Assignment statements keep their operator (GRAMMAR 4.2): `a += 1` is not rewritten to `a = a + 1`.

use super::file::{assert_fault, ok};
use crate::FaultTag;

fn body(statement: &str) -> String {
    ok(&format!("f() {{ {statement} }}"))
}

#[test]
fn every_compound_operator_is_kept() {
    for op in [
        "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=",
    ] {
        assert_eq!(
            body(&format!("x {op} 1")),
            format!("f() none {{\n    x {op} 1\n}}"),
            "{op}"
        );
    }
}

#[test]
fn the_target_may_be_a_field_an_index_or_a_dereference() {
    assert_eq!(body("a.b -= 2"), "f() none {\n    a.b -= 2\n}");
    assert_eq!(body("a[0] *= 3"), "f() none {\n    a[0] *= 3\n}");
    assert_eq!(body("*p += 1"), "f() none {\n    *p += 1\n}");
}

#[test]
fn the_value_is_a_whole_expression() {
    assert_eq!(
        body("x += a * 2 + 1"),
        "f() none {\n    x += (a * 2) + 1\n}"
    );
    assert_eq!(
        body("x <<= if a { 1 } else { 2 }"),
        "f() none {\n    x <<= if a {\n        1\n    } else {\n        2\n    }\n}"
    );
}

#[test]
fn a_compound_operator_needs_a_place_on_the_left() {
    assert_fault("f() { 1 += 2 }", FaultTag::InvalidAssignTarget);
    assert_fault("f() { g() += 2 }", FaultTag::InvalidAssignTarget);
}

#[test]
fn a_compound_operator_needs_a_value() {
    assert_fault("f() { x += }", FaultTag::ExpectedExactToken);
}
