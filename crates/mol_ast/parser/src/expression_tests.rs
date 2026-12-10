use ::utils::{collections::shared_str::SharedStrFactory, span::FileId};
use ast::{Crate, ExpressionId, ExpressionKind, GlobalContext, PackageId, StatementKind};
use tokenizer::token::Literal;

use crate::parse;

/// Parse `src` and return an s-expression per top level statement (joined by
/// newlines) plus the fault messages. Only depends on the `ast` types.
fn dump(src: &str) -> (String, Vec<String>) {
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
    let code = file
        .items
        .iter()
        .map(|id| match &krate.statements.get(*id).unwrap().kind {
            StatementKind::Expression { value, .. } => sexpr(krate, *value),
            other => format!("<{other:?}>"),
        })
        .collect::<Vec<_>>()
        .join("\n");
    let faults = krate.faults.iter().map(|f| f.kind.to_string()).collect();
    (code, faults)
}

/// `(op left right)` for binary, `(op operand)` for unary, `(& x)` / `(&mut x)` for
/// references, `(* x)` for deref, `()` for none, literals and names as written.
fn sexpr(krate: &Crate, id: ExpressionId) -> String {
    let node = |id| sexpr(krate, id);
    match &krate.expressions.get(id).unwrap().kind {
        ExpressionKind::None => "()".to_string(),
        ExpressionKind::Literal(literal) => match literal {
            Literal::Int(v) => v.to_string(),
            Literal::Uint(v) => v.to_string(),
            Literal::Float(v) => v.to_string(),
            Literal::Char(v) => format!("{v:?}"),
            Literal::Bool(v) => v.to_string(),
            Literal::String(v) => format!("{:?}", v.str.to_string()),
        },
        ExpressionKind::Binding(ast::Binding::Variable(ident)) => ident.as_str().to_string(),
        ExpressionKind::Binary { left, operator, right } => {
            format!("({} {} {})", operator.kind.as_str(), node(*left), node(*right))
        }
        ExpressionKind::Unary { left, operator } => {
            format!("({} {})", operator.kind.as_str(), node(*left))
        }
        ExpressionKind::Ref { left, mutable } => {
            format!("({} {})", if *mutable { "&mut" } else { "&" }, node(*left))
        }
        ExpressionKind::Deref(inner) => format!("(* {})", node(*inner)),
        other => format!("<{other:?}>"),
    }
}

/// Parse `src`, require no faults and return the canonical dump (operands are
/// parenthesized, so the dump exposes the tree shape).
fn tree(src: &str) -> String {
    let (code, faults) = dump(src);
    assert!(faults.is_empty(), "unexpected faults for {src:?}: {faults:?}");
    code
}

fn fault(src: &str) -> Vec<String> {
    let (_, faults) = dump(src);
    assert!(!faults.is_empty(), "expected a fault for {src:?}");
    faults
}

// ---------- primaries ----------

#[test]
fn integer_literal_is_a_single_expression_statement() {
    assert_eq!(tree("1"), "1");
}

#[test]
fn float_string_and_char_literals() {
    assert_eq!(tree("1.5"), "1.5");
    assert_eq!(tree("\"a\""), "\"a\"");
    assert_eq!(tree("'c'"), "'c'");
}

#[test]
fn identifier_operand() {
    assert_eq!(tree("1 + a"), "(+ 1 a)");
}

#[test]
fn none_literal_operand() {
    assert_eq!(tree("1 + ()"), "(+ 1 ())");
}

// ---------- binary operators ----------

#[test]
fn single_binary_operator() {
    for op in ["+", "-", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=", "&", "|", "^", "||"] {
        assert_eq!(tree(&format!("1 {op} 2")), format!("({op} 1 2)"));
    }
}

#[test]
fn root_and_range_operators() {
    assert_eq!(tree("2 </ 8"), "(</ 2 8)");
    assert_eq!(tree("1 .. 2"), "(.. 1 2)");
    assert_eq!(tree("1 ..= 2"), "(..= 1 2)");
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    assert_eq!(tree("1 + 2 * 3"), "(+ 1 (* 2 3))");
    assert_eq!(tree("1 * 2 + 3"), "(+ (* 1 2) 3)");
}

#[test]
fn equal_precedence_is_left_associative() {
    assert_eq!(tree("1 - 2 - 3"), "(- (- 1 2) 3)");
    assert_eq!(tree("1 + 2 + 3"), "(+ (+ 1 2) 3)");
    assert_eq!(tree("1 + 2 * 3 - 4 / 5 % 6"), "(- (+ 1 (* 2 3)) (% (/ 4 5) 6))");
}

#[test]
fn bitwise_precedence_and_over_xor_over_or() {
    assert_eq!(tree("1 | 2 ^ 3 & 4"), "(| 1 (^ 2 (& 3 4)))");
}

#[test]
fn comparison_binds_tighter_than_logical_or() {
    assert_eq!(tree("1 < 2 || 3 > 4"), "(|| (< 1 2) (> 3 4))");
}

#[test]
fn arithmetic_binds_tighter_than_comparison() {
    assert_eq!(tree("1 + 2 == 3"), "(== (+ 1 2) 3)");
}

#[test]
fn comparison_chain_groups_left() {
    assert_eq!(tree("1 < 2 == 3"), "(== (< 1 2) 3)");
}

#[test]
fn range_binds_loosest() {
    assert_eq!(tree("1 + 2 .. 3 * 4"), "(.. (+ 1 2) (* 3 4))");
}

// ---------- unary operators ----------

#[test]
fn unary_minus_and_not_on_identifiers() {
    assert_eq!(tree("-a"), "(- a)");
    assert_eq!(tree("!a"), "(! a)");
}

#[test]
fn unary_binds_tighter_than_binary() {
    assert_eq!(tree("- a + b"), "(+ (- a) b)");
    assert_eq!(tree("!a == b"), "(== (! a) b)");
}

#[test]
fn stacked_unary_operators_nest() {
    assert_eq!(tree("!!a"), "(! (! a))");
    assert_eq!(tree("- - a"), "(- (- a))");
}

#[test]
fn ref_and_mut_ref_are_expressions() {
    assert_eq!(tree("&a"), "(& a)");
    assert_eq!(tree("&mut a"), "(&mut a)");
}

// ---------- statement boundaries ----------

#[test]
fn trailing_semicolon_ends_the_statement() {
    assert_eq!(tree("1 + 2;"), "(+ 1 2)");
}

#[test]
fn line_comment_after_expression_is_ignored() {
    assert_eq!(tree("1 + 2 // comment"), "(+ 1 2)");
}

#[test]
fn expressions_on_separate_lines_are_separate_statements() {
    assert_eq!(tree("1 + 2\n3 * 4"), "(+ 1 2)\n(* 3 4)");
}

// ---------- faults ----------

#[test]
fn missing_right_operand_is_a_fault() {
    let faults = fault("1 +");
    assert!(faults[0].contains("invalid as start of expression"), "{faults:?}");
}

#[test]
fn unknown_binary_symbol_is_a_fault() {
    let faults = fault("1 + 2 ?");
    assert!(!faults.is_empty());
}

#[test]
fn fault_does_not_stop_later_statements() {
    let (code, faults) = dump("1 +\n2 * 3");
    assert!(!faults.is_empty());
    assert!(code.contains("(* 2 3)"), "{code:?}");
}

// ---------- known gaps (operators the lexer knows but the parser does not map) ----------

#[test]
#[ignore = "`&&` has no entry in parser `Operator`, so it is rejected"]
fn logical_and_is_a_binary_operator() {
    assert_eq!(tree("1 && 2 || 3"), "(|| (&& 1 2) 3)");
}

#[test]
#[ignore = "`<<` and `>>` have no entry in parser `Operator`"]
fn shift_operators_are_binary_operators() {
    assert_eq!(tree("1 << 2 + 3"), "(<< 1 (+ 2 3))");
    assert_eq!(tree("1 >> 2"), "(>> 1 2)");
}

#[test]
#[ignore = "`**` has no entry in parser `Operator`"]
fn power_operator_is_a_binary_operator() {
    assert_eq!(tree("2 ** 3"), "(** 2 3)");
}
