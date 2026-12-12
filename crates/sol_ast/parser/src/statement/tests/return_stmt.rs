use ast::BinaryOperatorKind as B;

use crate::tests::{Stmt, assert_stmt, bin, int, parse_source, var};

#[test]
fn bare_return() {
    assert_stmt("return", Stmt::Return(None));
}

#[test]
fn return_a_literal() {
    assert_stmt("return 1", Stmt::Return(Some(int(1))));
}

#[test]
fn return_an_expression() {
    assert_stmt(
        "return a + 1",
        Stmt::Return(Some(bin(B::Add, var("a"), int(1)))),
    );
}

#[test]
fn return_ends_at_the_end_of_the_line() {
    let parsed = parse_source("return 1\nreturn");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(
        parsed.statements,
        vec![Stmt::Return(Some(int(1))), Stmt::Return(None)]
    );
}

#[test]
fn return_with_trailing_semicolon() {
    assert_stmt("return 1;", Stmt::Return(Some(int(1))));
}

#[test]
fn return_before_a_semicolon_has_no_value() {
    assert_stmt("return;", Stmt::Return(None));
}
