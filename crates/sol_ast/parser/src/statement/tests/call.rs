use std::time::Duration;

use ast::{BinaryOperatorKind as B, FaultKind, TypeModifier};

use crate::tests::{
    Expr, Stmt, assert_stmt, bin, faults, int, parse_source, parse_source_within, var,
};

fn call(name: &str, args: Vec<Expr>) -> Expr {
    Expr::Call {
        name: name.to_string(),
        args: args.into_iter().map(|value| (None, value)).collect(),
    }
}

fn labelled(name: &str, args: Vec<(&str, Expr)>) -> Expr {
    Expr::Call {
        name: name.to_string(),
        args: args
            .into_iter()
            .map(|(label, value)| (Some(label.to_string()), value))
            .collect(),
    }
}

fn expression(value: Expr) -> Stmt {
    Stmt::Expression(value)
}

// ---------- plain calls ----------

#[test]
fn call_without_arguments() {
    assert_stmt("add()", expression(call("add", vec![])));
}

#[test]
fn call_with_one_argument() {
    assert_stmt("add(1)", expression(call("add", vec![int(1)])));
}

#[test]
fn call_with_several_arguments() {
    assert_stmt(
        "add(1, 2, 3)",
        expression(call("add", vec![int(1), int(2), int(3)])),
    );
}

#[test]
fn call_with_identifier_arguments() {
    assert_stmt(
        "add(a, b)",
        expression(call("add", vec![var("a"), var("b")])),
    );
}

#[test]
fn call_arguments_are_full_expressions() {
    assert_stmt(
        "add(1 + 2, b * 3)",
        expression(call(
            "add",
            vec![bin(B::Add, int(1), int(2)), bin(B::Mul, var("b"), int(3))],
        )),
    );
}

#[test]
fn call_name_keeps_its_exact_text() {
    assert_stmt(
        "snake_case9(1)",
        expression(call("snake_case9", vec![int(1)])),
    );
}

#[test]
fn space_before_the_parenthesis_is_allowed() {
    assert_stmt("add (1)", expression(call("add", vec![int(1)])));
}

#[test]
fn trailing_comma_is_accepted() {
    assert_stmt("add(1, 2,)", expression(call("add", vec![int(1), int(2)])));
}

#[test]
fn call_with_trailing_semicolon() {
    assert_stmt("add(1);", expression(call("add", vec![int(1)])));
}

#[test]
fn call_with_trailing_comment() {
    assert_stmt("add(1) // note", expression(call("add", vec![int(1)])));
}

// ---------- nesting ----------

#[test]
fn call_as_an_argument() {
    assert_stmt(
        "add(add(1, 2), 3)",
        expression(call("add", vec![call("add", vec![int(1), int(2)]), int(3)])),
    );
}

#[test]
fn deeply_nested_calls() {
    assert_stmt(
        "a(b(c(1)))",
        expression(call("a", vec![call("b", vec![call("c", vec![int(1)])])])),
    );
}

#[test]
fn calls_inside_an_argument_expression() {
    assert_stmt(
        "add(f(1) + g(2), 3)",
        expression(call(
            "add",
            vec![
                bin(B::Add, call("f", vec![int(1)]), call("g", vec![int(2)])),
                int(3),
            ],
        )),
    );
}

// ---------- labelled arguments ----------

#[test]
fn labelled_arguments() {
    assert_stmt(
        "add(a: 1, b: 2)",
        expression(labelled("add", vec![("a", int(1)), ("b", int(2))])),
    );
}

#[test]
fn labelled_argument_value_is_a_full_expression() {
    assert_stmt(
        "add(a: 1 + 2)",
        expression(labelled("add", vec![("a", bin(B::Add, int(1), int(2)))])),
    );
}

#[test]
fn positional_and_labelled_arguments_can_mix() {
    assert_stmt(
        "add(1, b: 2)",
        expression(Expr::Call {
            name: "add".to_string(),
            args: vec![(None, int(1)), (Some("b".to_string()), int(2))],
        }),
    );
}

// ---------- calls as values ----------

#[test]
fn call_as_a_declare_value() {
    assert_stmt(
        "x := add(1, 2)",
        Stmt::Declare {
            name: Some("x".to_string()),
            ty: None,
            modifier: TypeModifier::Immut,
            value: call("add", vec![int(1), int(2)]),
        },
    );
}

#[test]
fn call_as_a_mut_and_const_declare_value() {
    for (src, modifier) in [
        ("mut x := add(1)", TypeModifier::Mut),
        ("const x = add(1)", TypeModifier::Comptime),
    ] {
        assert_stmt(
            src,
            Stmt::Declare {
                name: Some("x".to_string()),
                ty: None,
                modifier,
                value: call("add", vec![int(1)]),
            },
        );
    }
}

#[test]
fn call_as_an_assign_value() {
    assert_stmt(
        "x = add(1)",
        Stmt::Assign {
            target: var("x"),
            value: call("add", vec![int(1)]),
        },
    );
}

#[test]
fn call_as_a_return_value() {
    assert_stmt(
        "return add(1)",
        Stmt::Return(Some(call("add", vec![int(1)]))),
    );
}

#[test]
fn call_as_the_right_operand() {
    assert_stmt(
        "1 + add(2)",
        expression(bin(B::Add, int(1), call("add", vec![int(2)]))),
    );
}

#[test]
fn call_inside_a_larger_expression_respects_precedence() {
    assert_stmt(
        "1 + add(2) * 3",
        expression(bin(
            B::Add,
            int(1),
            bin(B::Mul, call("add", vec![int(2)]), int(3)),
        )),
    );
}

// ---------- statement boundaries ----------

#[test]
fn calls_on_separate_lines_are_separate_statements() {
    let parsed = parse_source("add(1)\nsub(2)\nmul(3)");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(
        parsed.statements,
        vec![
            expression(call("add", vec![int(1)])),
            expression(call("sub", vec![int(2)])),
            expression(call("mul", vec![int(3)])),
        ]
    );
}

#[test]
fn call_between_declares() {
    let parsed = parse_source("a := 1\nadd(a)\nb := 2");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(parsed.statements.len(), 3);
    assert_eq!(
        parsed.statements[1],
        expression(call("add", vec![var("a")]))
    );
}

// ---------- faults ----------

#[test]
fn unclosed_argument_list_is_a_fault() {
    let faults = faults("add(1");

    assert!(
        matches!(faults[0], FaultKind::UnexpectedEndOfFileInExpression),
        "{faults:?}"
    );
}

#[test]
fn missing_comma_between_arguments_is_an_expected_token_fault() {
    let faults = faults("add(1 2)");

    assert!(
        matches!(faults[0], FaultKind::ExpectedExactToken { .. }),
        "{faults:?}"
    );
}

#[test]
fn lone_comma_is_an_invalid_expression_start() {
    let faults = faults("add(,)");

    assert!(
        matches!(faults[0], FaultKind::InvalidExpressionStart(_)),
        "{faults:?}"
    );
}

#[test]
fn doubled_comma_is_an_invalid_expression_start() {
    let faults = faults("add(1,,2)");

    assert!(
        matches!(faults[0], FaultKind::InvalidExpressionStart(_)),
        "{faults:?}"
    );
}

// ---------- comparisons after an identifier (`<` is also the generic opener) ----------

/// Parses within a time limit so a parser loop fails the test instead of hanging it.
fn parsed_in_time(src: &str) -> Vec<Stmt> {
    let parsed = parse_source_within(src, Duration::from_secs(2))
        .unwrap_or_else(|| panic!("parser did not finish within 2 seconds for {src:?}"));

    assert!(
        parsed.faults.is_empty(),
        "faults for {src:?}: {:?}",
        parsed.faults
    );
    parsed.statements
}

#[test]
fn identifier_compared_with_a_literal() {
    assert_eq!(
        parsed_in_time("a < 1"),
        vec![expression(bin(B::Lesser, var("a"), int(1)))]
    );
}

#[test]
fn comparison_as_a_declare_value() {
    assert_eq!(
        parsed_in_time("x := a < b"),
        vec![Stmt::Declare {
            name: Some("x".to_string()),
            ty: None,
            modifier: TypeModifier::Immut,
            value: bin(B::Lesser, var("a"), var("b")),
        }]
    );
}

#[test]
fn comparison_as_a_return_value() {
    assert_eq!(
        parsed_in_time("return a < b"),
        vec![Stmt::Return(Some(bin(B::Lesser, var("a"), var("b"))))]
    );
}

#[test]
fn comparison_without_spaces() {
    assert_eq!(
        parsed_in_time("a<b"),
        vec![expression(bin(B::Lesser, var("a"), var("b")))]
    );
}

#[test]
fn comparison_binds_looser_than_arithmetic_on_both_sides() {
    assert_eq!(
        parsed_in_time("a < b + 1"),
        vec![expression(bin(
            B::Lesser,
            var("a"),
            bin(B::Add, var("b"), int(1))
        ))]
    );
    assert_eq!(
        parsed_in_time("1 + a < b"),
        vec![expression(bin(
            B::Lesser,
            bin(B::Add, int(1), var("a")),
            var("b")
        ))]
    );
}

#[test]
fn chained_comparisons_group_left() {
    assert_eq!(
        parsed_in_time("a < b < c"),
        vec![expression(bin(
            B::Lesser,
            bin(B::Lesser, var("a"), var("b")),
            var("c")
        ))]
    );
    assert_eq!(
        parsed_in_time("a < b > c"),
        vec![expression(bin(
            B::Greater,
            bin(B::Lesser, var("a"), var("b")),
            var("c")
        ))]
    );
}

#[test]
fn comparison_as_a_call_argument() {
    assert_eq!(
        parsed_in_time("f(a < b)"),
        vec![expression(call(
            "f",
            vec![bin(B::Lesser, var("a"), var("b"))]
        ))]
    );
}

#[test]
fn comparison_with_nothing_after_it_is_a_fault_not_a_hang() {
    let parsed = parse_source_within("a <", Duration::from_secs(2))
        .expect("parser did not finish within 2 seconds");

    assert!(
        parsed
            .faults
            .iter()
            .any(|f| matches!(f, FaultKind::InvalidExpressionStart(_))),
        "{:?}",
        parsed.faults
    );
}

// ---------- generic calls (`name<T = Type>(args)`) ----------
// The type arguments are parsed but `ExpressionKind::Call` has nowhere to keep them yet,
// so these only check that the call itself comes out right.

#[test]
fn generic_call_with_one_type_argument() {
    assert_eq!(
        parsed_in_time("add<T = i32>(1)"),
        vec![expression(call("add", vec![int(1)]))]
    );
}

#[test]
fn generic_call_with_several_type_arguments() {
    assert_eq!(
        parsed_in_time("add<T = i32, U = u8>(1, 2)"),
        vec![expression(call("add", vec![int(1), int(2)]))]
    );
}

#[test]
fn generic_call_with_a_custom_type_argument() {
    assert_eq!(
        parsed_in_time("add<T = Foo>(1)"),
        vec![expression(call("add", vec![int(1)]))]
    );
}

#[test]
fn generic_call_without_arguments() {
    assert_eq!(
        parsed_in_time("add<T = i32>()"),
        vec![expression(call("add", vec![]))]
    );
}

#[test]
fn generic_call_as_a_declare_value() {
    assert_eq!(
        parsed_in_time("x := add<T = i32>(1)"),
        vec![Stmt::Declare {
            name: Some("x".to_string()),
            ty: None,
            modifier: TypeModifier::Immut,
            value: call("add", vec![int(1)]),
        }]
    );
}

#[test]
fn unclosed_generic_list_is_a_fault_not_a_hang() {
    let parsed = parse_source_within("add<T = i32(1)", Duration::from_secs(2))
        .expect("parser did not finish within 2 seconds");

    assert!(!parsed.faults.is_empty());
}

#[test]
fn empty_generic_list_is_a_fault_not_a_hang() {
    let parsed = parse_source_within("add<>(1)", Duration::from_secs(2))
        .expect("parser did not finish within 2 seconds");

    assert!(!parsed.faults.is_empty());
}

// ---------- known gaps ----------

#[test]
#[ignore = "newlines inside an argument list are not skipped"]
fn arguments_may_span_several_lines() {
    assert_stmt(
        "add(\n1,\n2\n)",
        expression(call("add", vec![int(1), int(2)])),
    );
}

#[test]
#[ignore = "a call at the start of a statement is returned as is, the rest of the expression is not parsed"]
fn call_as_the_left_operand_of_a_statement() {
    assert_stmt(
        "add(1, 2) + 3",
        expression(bin(B::Add, call("add", vec![int(1), int(2)]), int(3))),
    );
}

#[test]
#[ignore = "`add(a:)` silently produces a call without arguments"]
fn label_without_a_value_is_a_fault() {
    assert!(!faults("add(a:)").is_empty());
}
