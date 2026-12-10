use ::utils::{collections::shared_str::SharedStrFactory, span::FileId};
use ast::{
    BinaryOperatorKind, Crate, ExpressionId, ExpressionKind, FaultKind, GlobalContext, PackageId,
    StatementKind, UnaryOperatorKind,
};
use tokenizer::token::Literal;

use crate::parse;

/// Comparable shape of an expression: only the node kinds and their operands, no
/// spans or ids. Expected values are built from real `ast` enums, never from text.
#[derive(Debug, PartialEq)]
enum Shape {
    None,
    Lit(Literal),
    Var(String),
    Bin(BinaryOperatorKind, Box<Shape>, Box<Shape>),
    Un(UnaryOperatorKind, Box<Shape>),
    Ref {
        mutable: bool,
        of: Box<Shape>,
    },
    Deref(Box<Shape>),
    /// a kind this helper has no shape for (fails any comparison on purpose)
    Other(String),
}

// ---------- expected-tree builders ----------

fn int(value: u64) -> Shape {
    Shape::Lit(Literal::Uint(value))
}
fn var(name: &str) -> Shape {
    Shape::Var(name.to_string())
}
fn bin(op: BinaryOperatorKind, left: Shape, right: Shape) -> Shape {
    Shape::Bin(op, Box::new(left), Box::new(right))
}
fn un(op: UnaryOperatorKind, operand: Shape) -> Shape {
    Shape::Un(op, Box::new(operand))
}
fn reference(mutable: bool, of: Shape) -> Shape {
    Shape::Ref {
        mutable,
        of: Box::new(of),
    }
}

// ---------- parsing ----------

struct Parsed {
    /// one shape per top level expression statement, in source order
    statements: Vec<Shape>,
    faults: Vec<FaultKind>,
}

fn parse_source(src: &str) -> Parsed {
    let mut context = GlobalContext::new();
    let crate_id = context.root();
    let mut factory = SharedStrFactory::new();

    let file = parse(
        src.as_bytes(),
        FileId::ERROR,
        PackageId::ERROR,
        crate_id,
        &mut context,
        &mut factory,
    )
    .unwrap_or_else(|fault| panic!("parse failed for {src:?}: {fault:?}"));

    let krate = context.root_crate();
    let statements = file
        .items
        .iter()
        .map(|id| match &krate.statements.get(*id).unwrap().kind {
            StatementKind::Expression { value, .. } => shape(krate, *value),
            other => Shape::Other(format!("{other:?}")),
        })
        .collect();

    Parsed {
        statements,
        faults: krate.faults.iter().map(|f| f.kind.clone()).collect(),
    }
}

fn shape(krate: &Crate, id: ExpressionId) -> Shape {
    let node = |id| Box::new(shape(krate, id));
    match &krate.expressions.get(id).unwrap().kind {
        ExpressionKind::None => Shape::None,
        ExpressionKind::Literal(literal) => Shape::Lit(literal.clone()),
        ExpressionKind::Binding(ast::VariablePattern::Variable { name, .. }) => {
            Shape::Var(name.str.to_string())
        }
        ExpressionKind::Binary {
            left,
            operator,
            right,
        } => Shape::Bin(operator.kind, node(*left), node(*right)),
        ExpressionKind::Unary { left, operator } => Shape::Un(operator.kind, node(*left)),
        ExpressionKind::Ref { left, mutable } => Shape::Ref {
            mutable: *mutable,
            of: node(*left),
        },
        ExpressionKind::Deref(inner) => Shape::Deref(node(*inner)),
        other => Shape::Other(format!("{other:?}")),
    }
}

/// Parse `src`, require no faults and require exactly one expression statement.
fn single(src: &str) -> Shape {
    let mut parsed = parse_source(src);
    assert!(
        parsed.faults.is_empty(),
        "unexpected faults for {src:?}: {:?}",
        parsed.faults
    );
    assert_eq!(parsed.statements.len(), 1, "statement count for {src:?}");
    parsed.statements.remove(0)
}

fn assert_parses(src: &str, expected: Shape) {
    assert_eq!(single(src), expected, "source: {src:?}");
}

fn faults(src: &str) -> Vec<FaultKind> {
    let parsed = parse_source(src);
    assert!(!parsed.faults.is_empty(), "expected a fault for {src:?}");
    parsed.faults
}

use BinaryOperatorKind as B;
use UnaryOperatorKind as U;

// ---------- primaries ----------

#[test]
fn integer_literal_is_a_single_expression_statement() {
    assert_parses("1", int(1));
}

#[test]
fn float_string_and_char_literals() {
    assert_eq!(single("1.5"), Shape::Lit(Literal::Float(1.5)));
    assert_eq!(single("'c'"), Shape::Lit(Literal::Char('c')));
    assert!(matches!(single("\"a\""), Shape::Lit(Literal::String(s)) if s.str.to_string() == "a"));
}

#[test]
fn identifier_operand() {
    assert_parses("1 + a", bin(B::Add, int(1), var("a")));
}

#[test]
fn none_literal_operand() {
    assert_parses("1 + ()", bin(B::Add, int(1), Shape::None));
}

// ---------- binary operators ----------

#[test]
fn every_binary_operator_maps_to_its_kind() {
    let cases = [
        ("+", B::Add),
        ("-", B::Sub),
        ("*", B::Mul),
        ("**", B::Pow),
        ("/", B::Div),
        ("%", B::Rem),
        ("</", B::Root),
        ("&", B::And),
        ("|", B::Or),
        ("^", B::Xor),
        ("<<", B::ShiftLeft),
        (">>", B::ShiftRight),
        ("==", B::Eq),
        ("!=", B::NotEq),
        ("<", B::Lesser),
        (">", B::Greater),
        ("<=", B::LesserEQ),
        (">=", B::GreaterEq),
        ("&&", B::LogicalAnd),
        ("||", B::LogicalOr),
        ("..", B::Range),
        ("..=", B::RangeInclusive),
    ];

    for (symbol, kind) in cases {
        assert_parses(&format!("1 {symbol} 2"), bin(kind, int(1), int(2)));
    }
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    assert_parses(
        "1 + 2 * 3",
        bin(B::Add, int(1), bin(B::Mul, int(2), int(3))),
    );
    assert_parses(
        "1 * 2 + 3",
        bin(B::Add, bin(B::Mul, int(1), int(2)), int(3)),
    );
}

#[test]
fn equal_precedence_is_left_associative() {
    assert_parses(
        "1 - 2 - 3",
        bin(B::Sub, bin(B::Sub, int(1), int(2)), int(3)),
    );
    assert_parses(
        "1 + 2 + 3",
        bin(B::Add, bin(B::Add, int(1), int(2)), int(3)),
    );
    assert_parses(
        "1 + 2 * 3 - 4 / 5 % 6",
        bin(
            B::Sub,
            bin(B::Add, int(1), bin(B::Mul, int(2), int(3))),
            bin(B::Rem, bin(B::Div, int(4), int(5)), int(6)),
        ),
    );
}

#[test]
fn bitwise_precedence_and_over_xor_over_or() {
    assert_parses(
        "1 | 2 ^ 3 & 4",
        bin(
            B::Or,
            int(1),
            bin(B::Xor, int(2), bin(B::And, int(3), int(4))),
        ),
    );
}

#[test]
fn comparison_binds_tighter_than_logical_or() {
    assert_parses(
        "1 < 2 || 3 > 4",
        bin(
            B::LogicalOr,
            bin(B::Lesser, int(1), int(2)),
            bin(B::Greater, int(3), int(4)),
        ),
    );
}

#[test]
fn arithmetic_binds_tighter_than_comparison() {
    assert_parses(
        "1 + 2 == 3",
        bin(B::Eq, bin(B::Add, int(1), int(2)), int(3)),
    );
}

#[test]
fn comparison_chain_groups_left() {
    assert_parses(
        "1 < 2 == 3",
        bin(B::Eq, bin(B::Lesser, int(1), int(2)), int(3)),
    );
}

#[test]
fn range_binds_loosest() {
    assert_parses(
        "1 + 2 .. 3 * 4",
        bin(
            B::Range,
            bin(B::Add, int(1), int(2)),
            bin(B::Mul, int(3), int(4)),
        ),
    );
}

#[test]
fn logical_and_binds_tighter_than_logical_or() {
    assert_parses(
        "1 && 2 || 3",
        bin(B::LogicalOr, bin(B::LogicalAnd, int(1), int(2)), int(3)),
    );
}

#[test]
fn shift_binds_looser_than_addition() {
    assert_parses(
        "1 << 2 + 3",
        bin(B::ShiftLeft, int(1), bin(B::Add, int(2), int(3))),
    );
}

// ---------- unary operators ----------

#[test]
fn unary_minus_and_not_on_identifiers() {
    assert_parses("-a", un(U::Negative, var("a")));
    assert_parses("!a", un(U::Not, var("a")));
}

#[test]
fn unary_binds_tighter_than_binary() {
    assert_parses("- a + b", bin(B::Add, un(U::Negative, var("a")), var("b")));
    assert_parses("!a == b", bin(B::Eq, un(U::Not, var("a")), var("b")));
}

#[test]
fn stacked_unary_operators_nest() {
    assert_parses("!!a", un(U::Not, un(U::Not, var("a"))));
    assert_parses("- - a", un(U::Negative, un(U::Negative, var("a"))));
}

#[test]
fn ref_and_mut_ref_are_expressions() {
    assert_parses("&a", reference(false, var("a")));
    assert_parses("&mut a", reference(true, var("a")));
}

// ---------- statement boundaries ----------

#[test]
fn trailing_semicolon_ends_the_statement() {
    assert_parses("1 + 2;", bin(B::Add, int(1), int(2)));
}

#[test]
fn line_comment_after_expression_is_ignored() {
    assert_parses("1 + 2 // comment", bin(B::Add, int(1), int(2)));
}

#[test]
fn expressions_on_separate_lines_are_separate_statements() {
    let parsed = parse_source("1 + 2\n3 * 4");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(
        parsed.statements,
        vec![bin(B::Add, int(1), int(2)), bin(B::Mul, int(3), int(4))]
    );
}

// ---------- faults ----------

#[test]
fn missing_right_operand_is_an_invalid_expression_start() {
    let faults = faults("1 +");

    assert!(
        matches!(faults[0], FaultKind::InvalidExpressionStart(_)),
        "{faults:?}"
    );
}

#[test]
fn unknown_binary_symbol_is_a_fault() {
    let faults = faults("1 + 2 ?");

    assert!(!faults.is_empty(), "{faults:?}");
}

#[test]
fn fault_does_not_stop_later_statements() {
    let parsed = parse_source("1 +\n2 * 3");

    assert!(!parsed.faults.is_empty());
    assert!(
        parsed.statements.contains(&bin(B::Mul, int(2), int(3))),
        "{:?}",
        parsed.statements
    );
}
