use ast::{BinaryOperatorKind as B, FaultKind};

use crate::tests::{Expr, Stmt, assert_stmt, bin, faults, int, parse_source, var};

fn assign(target: &str, value: Expr) -> Stmt {
    Stmt::Assign {
        target: var(target),
        value,
    }
}

#[test]
fn assign_literal() {
    assert_stmt("a = 1", assign("a", int(1)));
}

#[test]
fn assign_expression() {
    assert_stmt("a = b + 1", assign("a", bin(B::Add, var("b"), int(1))));
}

#[test]
fn assign_from_another_variable() {
    assert_stmt("a = b", assign("a", var("b")));
}

#[test]
fn assign_value_respects_precedence() {
    assert_stmt(
        "a = 1 + 2 * 3",
        assign("a", bin(B::Add, int(1), bin(B::Mul, int(2), int(3)))),
    );
}

#[test]
fn assign_with_trailing_semicolon() {
    assert_stmt("a = 1;", assign("a", int(1)));
}

#[test]
fn assign_is_not_a_declare() {
    let parsed = parse_source("a = 1");

    assert!(!matches!(parsed.statements[0], Stmt::Declare { .. }));
}

#[test]
fn declare_then_assign_to_the_same_name() {
    let parsed = parse_source("x := 1\nx = 2");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(parsed.statements.len(), 2);
    assert!(matches!(parsed.statements[0], Stmt::Declare { .. }));
    assert_eq!(parsed.statements[1], assign("x", int(2)));
}

#[test]
fn several_assigns_on_separate_lines() {
    let parsed = parse_source("a = 1\nb = 2\na = b");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(
        parsed.statements,
        vec![
            assign("a", int(1)),
            assign("b", int(2)),
            assign("a", var("b"))
        ]
    );
}

#[test]
fn assign_without_a_value_is_a_fault() {
    let faults = faults("a = ");

    assert!(
        matches!(faults[0], FaultKind::InvalidExpressionStart(_)),
        "{faults:?}"
    );
}

#[test]
fn assign_to_a_literal_is_a_fault() {
    assert!(!faults("1 = 2").is_empty());
}

#[test]
#[ignore = "skip_over_statement bumps first, so a fault on the end-of-line token also swallows the next statement"]
fn fault_in_one_assign_does_not_stop_the_next() {
    let parsed = parse_source("a =\nb = 2");

    assert!(!parsed.faults.is_empty());
    assert_eq!(parsed.statements.last(), Some(&assign("b", int(2))));
}

// ---------- known gaps ----------

#[test]
#[ignore = "compound assignment on an identifier is not reached: `a += 1` falls to the expression parser"]
fn compound_assign_desugars_to_a_binary_expression() {
    let cases = [
        ("+=", B::Add),
        ("-=", B::Sub),
        ("*=", B::Mul),
        ("/=", B::Div),
        ("%=", B::Rem),
        ("|=", B::Or),
        ("^=", B::Xor),
        ("&=", B::And),
    ];

    for (symbol, op) in cases {
        assert_stmt(
            &format!("a {symbol} 2"),
            assign("a", bin(op, var("a"), int(2))),
        );
    }
}

#[test]
#[ignore = "`a i32 = 1` silently drops the type and parses as a plain assign"]
fn assign_with_a_type_is_a_fault() {
    assert!(!faults("a i32 = 1").is_empty());
}
