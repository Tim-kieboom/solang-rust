use ::utils::collections::shared_str::SharedStr;
use ast::{BinaryOperatorKind as B, FaultKind, TypeModifier, TypeNode};
use tokenizer::token::internal_type::InternalType;

use crate::tests::{Stmt, assert_stmt, bin, faults, int, parse_source, var};

fn declare(name: &str, modifier: TypeModifier, value: crate::tests::Expr) -> Stmt {
    Stmt::Declare {
        name: Some(name.to_string()),
        ty: None,
        modifier,
        value,
    }
}

fn typed(name: &str, modifier: TypeModifier, ty: TypeNode, value: crate::tests::Expr) -> Stmt {
    Stmt::Declare {
        name: Some(name.to_string()),
        ty: Some(ty),
        modifier,
        value,
    }
}

fn internal(ty: InternalType) -> TypeNode {
    TypeNode::Internal(ty)
}

// ---------- plain `:=` ----------

#[test]
fn declare_is_immutable_by_default() {
    assert_stmt("a := 1", declare("a", TypeModifier::Immut, int(1)));
}

#[test]
fn declare_typed_is_immutable_by_default() {
    assert_stmt(
        "a int := 1",
        typed(
            "a",
            TypeModifier::Immut,
            TypeNode::Internal(InternalType::Int),
            int(1),
        ),
    );
}

#[test]
fn declare_value_is_a_full_expression() {
    assert_stmt(
        "a := 1 + 2 * 3",
        declare(
            "a",
            TypeModifier::Immut,
            bin(B::Add, int(1), bin(B::Mul, int(2), int(3))),
        ),
    );
}

#[test]
fn declare_from_another_variable() {
    assert_stmt("a := b", declare("a", TypeModifier::Immut, var("b")));
}

#[test]
fn declare_with_trailing_semicolon() {
    assert_stmt("a := 1;", declare("a", TypeModifier::Immut, int(1)));
}

#[test]
fn declare_with_trailing_comment() {
    assert_stmt("a := 1 // note", declare("a", TypeModifier::Immut, int(1)));
}

#[test]
fn declare_name_keeps_its_exact_text() {
    assert_stmt(
        "snake_case9 := 1",
        declare("snake_case9", TypeModifier::Immut, int(1)),
    );
}

#[test]
fn declares_on_separate_lines_are_separate_statements() {
    let parsed = parse_source("a := 1\nb := 2\nc := a + b");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(
        parsed.statements,
        vec![
            declare("a", TypeModifier::Immut, int(1)),
            declare("b", TypeModifier::Immut, int(2)),
            declare("c", TypeModifier::Immut, bin(B::Add, var("a"), var("b"))),
        ]
    );
}

#[test]
fn blank_lines_between_declares_are_skipped() {
    let parsed = parse_source("\n\na := 1\n\n\nb := 2\n");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(parsed.statements.len(), 2);
}

// ---------- mut ----------

#[test]
fn mut_declare_is_mutable() {
    assert_stmt("mut a := 1", declare("a", TypeModifier::Mut, int(1)));
}

#[test]
fn mut_declare_also_accepts_plain_assign() {
    assert_stmt("mut a = 1", declare("a", TypeModifier::Mut, int(1)));
}

#[test]
fn mut_declare_with_type() {
    assert_stmt(
        "mut a i32 := 1",
        typed("a", TypeModifier::Mut, internal(InternalType::I32), int(1)),
    );
}

#[test]
fn mut_declare_with_custom_type() {
    assert_stmt(
        "mut a Foo := b",
        typed(
            "a",
            TypeModifier::Mut,
            TypeNode::Custom(SharedStr::new("Foo")),
            var("b"),
        ),
    );
}

#[test]
fn mut_underscore_is_the_discard_pattern() {
    assert_stmt(
        "mut _ := 1",
        Stmt::Declare {
            name: None,
            ty: None,
            modifier: TypeModifier::Mut,
            value: int(1),
        },
    );
}

// ---------- const ----------

#[test]
fn const_declare_is_comptime() {
    assert_stmt("const a := 1", declare("a", TypeModifier::Comptime, int(1)));
}

#[test]
fn const_declare_also_accepts_plain_assign() {
    assert_stmt("const a = 1", declare("a", TypeModifier::Comptime, int(1)));
}

#[test]
fn const_declare_with_type() {
    assert_stmt(
        "const a i32 = 1",
        typed(
            "a",
            TypeModifier::Comptime,
            internal(InternalType::I32),
            int(1),
        ),
    );
}

#[test]
fn const_declare_with_expression_value() {
    assert_stmt(
        "const a := 1 + 2",
        declare("a", TypeModifier::Comptime, bin(B::Add, int(1), int(2))),
    );
}

// ---------- every internal type ----------

#[test]
fn declare_accepts_every_internal_type() {
    let types = [
        ("u8", InternalType::U8),
        ("u16", InternalType::U16),
        ("u32", InternalType::U32),
        ("u64", InternalType::U64),
        ("i8", InternalType::I8),
        ("i16", InternalType::I16),
        ("i32", InternalType::I32),
        ("i64", InternalType::I64),
        ("f32", InternalType::F32),
        ("f64", InternalType::F64),
        ("bool", InternalType::Bool),
        ("char", InternalType::Char),
    ];

    for (text, ty) in types {
        assert_stmt(
            &format!("mut a {text} := 1"),
            typed("a", TypeModifier::Mut, internal(ty), int(1)),
        );
    }
}

// ---------- faults ----------

#[test]
fn declare_without_a_value_is_a_fault() {
    let faults = faults("a :=");

    assert!(
        matches!(faults[0], FaultKind::InvalidExpressionStart(_)),
        "{faults:?}"
    );
}

#[test]
fn declare_with_the_value_on_the_next_line_is_a_fault() {
    assert!(!faults("a :=\n1").is_empty());
}

#[test]
fn double_declare_symbol_is_a_fault() {
    assert!(!faults("a := := 1").is_empty());
}

#[test]
fn mut_without_a_name_is_an_expected_ident_fault() {
    let faults = faults("mut := 1");

    assert!(
        matches!(faults[0], FaultKind::ExpectedIdent(_)),
        "{faults:?}"
    );
}

#[test]
fn mut_without_assign_symbol_is_an_invalid_assign_fault() {
    let faults = faults("mut a");

    assert!(
        matches!(faults[0], FaultKind::InvalidAssignSymbol(_)),
        "{faults:?}"
    );
}

#[test]
fn mut_with_a_compound_assign_symbol_is_an_invalid_assign_fault() {
    let faults = faults("mut a += 1");

    assert!(
        matches!(faults[0], FaultKind::InvalidAssignSymbol(_)),
        "{faults:?}"
    );
}

#[test]
fn const_with_a_compound_assign_symbol_is_an_invalid_assign_fault() {
    let faults = faults("const a += 1");

    assert!(
        matches!(faults[0], FaultKind::InvalidAssignSymbol(_)),
        "{faults:?}"
    );
}

#[test]
fn const_without_a_name_is_an_expected_ident_fault() {
    let faults = faults("const");

    assert!(
        matches!(faults[0], FaultKind::ExpectedIdent(_)),
        "{faults:?}"
    );
}

#[test]
fn two_types_in_a_row_is_a_fault() {
    let faults = faults("a i32 j32 := 1");

    assert!(
        matches!(faults[0], FaultKind::InvalidForIdent),
        "{faults:?}"
    );
}

#[test]
#[ignore = "skip_over_statement bumps first, so a fault on the end-of-line token also swallows the next statement"]
fn fault_in_one_declare_does_not_stop_the_next() {
    let parsed = parse_source("a :=\nb := 2");

    assert!(!parsed.faults.is_empty());
    assert_eq!(
        parsed.statements.last(),
        Some(&declare("b", TypeModifier::Immut, int(2)))
    );
}

// ---------- known gaps ----------

#[test]
#[ignore = "`a i32 := 1` takes the variable name as the type: the type is parsed before the token is advanced"]
fn declare_with_type_without_mut() {
    assert_stmt(
        "a i32 := 1",
        typed(
            "a",
            TypeModifier::Immut,
            internal(InternalType::I32),
            int(1),
        ),
    );
}

#[test]
#[ignore = "`_` is lexed as an identifier, so a plain `_ := 1` gives Variable(\"_\") (only `mut _` is Discard)"]
fn underscore_declare_is_the_discard_pattern() {
    assert_stmt(
        "_ := 1",
        Stmt::Declare {
            name: None,
            ty: None,
            modifier: TypeModifier::Immut,
            value: int(1),
        },
    );
}

#[test]
#[ignore = "a second expression on the same line is silently taken as the next statement"]
fn declare_followed_by_junk_on_the_same_line_is_a_fault() {
    assert!(!faults("a := 1 2").is_empty());
}
