use ::utils::{collections::shared_str::SharedStrFactory, span::FileId};
use ast::{
    BinaryOperatorKind, BodyId, Crate, ExpressionId, ExpressionKind, FaultKind, GlobalContext,
    IfBranch, PackageId, StatementId, StatementKind, UnaryOperatorKind,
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
    Body(Vec<Shape>),
    If {
        condition: Box<Shape>,
        then: Vec<Shape>,
        branch: Option<Box<Branch>>,
    },
    For {
        kind: ForShape,
        body: Vec<Shape>,
    },
    /// a kind this helper has no shape for (fails any comparison on purpose)
    Other(String),
}

#[derive(Debug, PartialEq)]
enum ForShape {
    Loop,
    While(Box<Shape>),
    Foreach {
        index: Option<Pat>,
        element: Pat,
        collection: Box<Shape>,
    },
}

/// A foreach loop variable: `None` name is the discard pattern `_`.
#[derive(Debug, PartialEq)]
struct Pat {
    name: Option<String>,
    ty: Option<ast::TypeNode>,
    modifier: ast::TypeModifier,
}

/// What follows the `then` body of an `if`.
#[derive(Debug, PartialEq)]
enum Branch {
    /// `else if ...`, always a `Shape::If`
    ElseIf(Shape),
    Else(Vec<Shape>),
}

// ---------- expected-tree builders ----------

fn int(value: u64) -> Shape {
    Shape::Lit(Literal::Uint(value))
}
fn var(name: &str) -> Shape {
    Shape::Var(name.to_string())
}
fn if_(condition: Shape, then: Vec<Shape>, branch: Option<Branch>) -> Shape {
    Shape::If {
        condition: Box::new(condition),
        then,
        branch: branch.map(Box::new),
    }
}
fn loop_(body: Vec<Shape>) -> Shape {
    Shape::For {
        kind: ForShape::Loop,
        body,
    }
}
fn while_(condition: Shape, body: Vec<Shape>) -> Shape {
    Shape::For {
        kind: ForShape::While(Box::new(condition)),
        body,
    }
}
fn foreach(index: Option<Pat>, element: Pat, collection: Shape, body: Vec<Shape>) -> Shape {
    Shape::For {
        kind: ForShape::Foreach {
            index,
            element,
            collection: Box::new(collection),
        },
        body,
    }
}
fn pat(name: &str) -> Pat {
    Pat {
        name: Some(name.to_string()),
        ty: None,
        modifier: ast::TypeModifier::Immut,
    }
}
fn else_(body: Vec<Shape>) -> Option<Branch> {
    Some(Branch::Else(body))
}
fn else_if(next: Shape) -> Option<Branch> {
    Some(Branch::ElseIf(next))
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
        .map(|id| statement_shape(krate, *id))
        .collect();

    Parsed {
        statements,
        faults: krate.faults.iter().map(|f| f.kind.clone()).collect(),
    }
}

fn statement_shape(krate: &Crate, id: StatementId) -> Shape {
    match &krate.statements.get(id).unwrap().kind {
        StatementKind::Expression { value, .. } => shape(krate, *value),
        other => Shape::Other(format!("{other:?}")),
    }
}

fn body_shapes(krate: &Crate, id: BodyId) -> Vec<Shape> {
    let body = krate.bodies.get(id).unwrap();
    body.statements
        .iter()
        .map(|id| statement_shape(krate, *id))
        .collect()
}

fn if_shape(krate: &Crate, node: &ast::If) -> Shape {
    let branch = node.branch.as_ref().map(|branch| {
        Box::new(match branch {
            IfBranch::If(next) => Branch::ElseIf(if_shape(krate, next)),
            IfBranch::Else(body) => Branch::Else(body_shapes(krate, *body)),
        })
    });

    Shape::If {
        condition: Box::new(shape(krate, node.condition)),
        then: body_shapes(krate, node.then),
        branch,
    }
}

fn pat_shape(krate_pat: &ast::DeclarePattern) -> Pat {
    Pat {
        name: match &krate_pat.kind {
            ast::DeclareKind::Discard => None,
            ast::DeclareKind::Variable(ident) => Some(ident.str.to_string()),
            ast::DeclareKind::Tuple(_) => unreachable!("the old parser has no tuple patterns"),
        },
        ty: krate_pat.ty.clone(),
        modifier: krate_pat.modifier,
    }
}

fn for_shape(krate: &Crate, node: &ast::For) -> Shape {
    let kind = match &node.kind {
        ast::ForKind::Loop => ForShape::Loop,
        ast::ForKind::While(condition) => ForShape::While(Box::new(shape(krate, *condition))),
        ast::ForKind::Foreach {
            index,
            element,
            collection,
        } => ForShape::Foreach {
            index: index.as_ref().map(pat_shape),
            element: pat_shape(element),
            collection: Box::new(shape(krate, *collection)),
        },
    };

    Shape::For {
        kind,
        body: body_shapes(krate, node.body),
    }
}

fn shape(krate: &Crate, id: ExpressionId) -> Shape {
    let node = |id| Box::new(shape(krate, id));
    match &krate.expressions.get(id).unwrap().kind {
        ExpressionKind::None => Shape::None,
        ExpressionKind::Literal(literal) => Shape::Lit(literal.clone()),
        ExpressionKind::Binding(ast::VariablePattern::Variable(name)) => {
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
        ExpressionKind::Body(body) => Shape::Body(body_shapes(krate, *body)),
        ExpressionKind::If(node) => if_shape(krate, node),
        ExpressionKind::For(node) => for_shape(krate, node),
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

// ---------- bodies ----------
// A `{` at the start of a statement is not parsed yet (named tuple pattern), so a
// body is reached as the then-body of `if true { .. }` or as an operand.

fn tru() -> Shape {
    Shape::Lit(Literal::Bool(true))
}
fn fals() -> Shape {
    Shape::Lit(Literal::Bool(false))
}

/// Statements of the body in `if true { <inner> }`, requires a clean parse.
fn body_of(inner: &str) -> Vec<Shape> {
    match single(&format!("if true {{{inner}}}")) {
        Shape::If { then, .. } => then,
        other => panic!("expected an if, got {other:?}"),
    }
}

#[test]
fn empty_body_has_no_statements() {
    assert_eq!(body_of(""), vec![]);
    assert_eq!(body_of("\n\n"), vec![]);
}

#[test]
fn body_with_one_statement() {
    assert_eq!(body_of(" 1 "), vec![int(1)]);
}

#[test]
fn body_statements_split_on_newlines() {
    assert_eq!(
        body_of("\n1\n2 + 3\n"),
        vec![int(1), bin(B::Add, int(2), int(3))]
    );
}

#[test]
fn body_statements_split_on_semicolons() {
    assert_eq!(body_of(" 1; 2 "), vec![int(1), int(2)]);
}

#[test]
fn body_ignores_blank_lines_and_stray_semicolons() {
    assert_eq!(body_of("\n\n;\n1\n;;\n\n"), vec![int(1)]);
}

#[test]
fn body_as_an_operand() {
    assert_parses("1 + { 2 }", bin(B::Add, int(1), Shape::Body(vec![int(2)])));
    assert_parses("1 + {}", bin(B::Add, int(1), Shape::Body(vec![])));
}

#[test]
fn body_nested_as_an_operand() {
    assert_eq!(
        body_of(" 1 + { 2 + { 3 } } "),
        vec![bin(
            B::Add,
            int(1),
            Shape::Body(vec![bin(B::Add, int(2), Shape::Body(vec![int(3)]))])
        )]
    );
}

#[test]
fn unclosed_body_is_an_expected_token_fault() {
    let faults = faults("if true { 1");

    assert!(
        faults
            .iter()
            .any(|f| matches!(f, FaultKind::ExpectedExactToken { .. })),
        "{faults:?}"
    );
}

#[test]
fn bad_statement_in_body_does_not_hide_the_next_one() {
    let parsed = parse_source("if true { 1 +\n2 }");

    assert!(!parsed.faults.is_empty());
    assert_eq!(parsed.statements, vec![if_(tru(), vec![int(2)], None)]);
}

#[test]
fn bad_statement_recovery_keeps_the_closing_brace() {
    // the fault is on the `}` itself, it must still close the body so `3` is a
    // separate top level statement
    let parsed = parse_source("if true { 1 + }\n3");

    assert!(!parsed.faults.is_empty());
    assert_eq!(parsed.statements.last(), Some(&int(3)));
}

// ---------- if ----------

#[test]
fn if_without_else() {
    assert_parses("if true { 1 }", if_(tru(), vec![int(1)], None));
}

#[test]
fn if_with_empty_body() {
    assert_parses("if true {}", if_(tru(), vec![], None));
}

#[test]
fn if_condition_is_a_full_expression() {
    assert_parses(
        "if 1 + 2 < 4 { 1 }",
        if_(
            bin(B::Lesser, bin(B::Add, int(1), int(2)), int(4)),
            vec![int(1)],
            None,
        ),
    );
}

#[test]
fn if_else() {
    assert_parses(
        "if true { 1 } else { 2 }",
        if_(tru(), vec![int(1)], else_(vec![int(2)])),
    );
}

#[test]
fn if_else_if_else_chain() {
    assert_parses(
        "if true { 1 } else if false { 2 } else { 3 }",
        if_(
            tru(),
            vec![int(1)],
            else_if(if_(fals(), vec![int(2)], else_(vec![int(3)]))),
        ),
    );
}

#[test]
fn if_else_if_without_final_else() {
    assert_parses(
        "if true { 1 } else if false { 2 }",
        if_(
            tru(),
            vec![int(1)],
            else_if(if_(fals(), vec![int(2)], None)),
        ),
    );
}

#[test]
fn long_else_if_chain_nests_to_the_right() {
    assert_parses(
        "if true { 1 } else if true { 2 } else if false { 3 } else { 4 }",
        if_(
            tru(),
            vec![int(1)],
            else_if(if_(
                tru(),
                vec![int(2)],
                else_if(if_(fals(), vec![int(3)], else_(vec![int(4)]))),
            )),
        ),
    );
}

#[test]
fn else_may_start_on_the_next_line() {
    assert_parses(
        "if true { 1 }\nelse { 2 }",
        if_(tru(), vec![int(1)], else_(vec![int(2)])),
    );
}

#[test]
fn multiline_if_with_statements() {
    assert_parses(
        "if true {\n1\n2\n} else {\n3\n}",
        if_(tru(), vec![int(1), int(2)], else_(vec![int(3)])),
    );
}

#[test]
fn if_nested_in_a_body() {
    assert_parses(
        "if true { if false { 1 } else { 2 } }",
        if_(
            tru(),
            vec![if_(fals(), vec![int(1)], else_(vec![int(2)]))],
            None,
        ),
    );
}

#[test]
fn statement_after_an_if_is_not_swallowed() {
    let parsed = parse_source("if true { 1 }\n2");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(
        parsed.statements,
        vec![if_(tru(), vec![int(1)], None), int(2)]
    );
}

#[test]
fn blank_lines_between_if_and_else_are_allowed() {
    assert_parses(
        "if true { 1 }\n\n\nelse { 2 }",
        if_(tru(), vec![int(1)], else_(vec![int(2)])),
    );
}

#[test]
fn if_without_a_body_is_a_fault() {
    let faults = faults("if true");

    assert!(
        faults
            .iter()
            .any(|f| matches!(f, FaultKind::ExpectedExactToken { .. })),
        "{faults:?}"
    );
}

#[test]
fn else_without_a_body_is_a_fault() {
    let faults = faults("if true { 1 } else");

    assert!(!faults.is_empty());
}

#[test]
fn stray_else_is_a_fault() {
    let faults = faults("else { 1 }");

    assert!(!faults.is_empty());
}

#[test]
fn second_else_is_a_fault() {
    let faults = faults("if true { 1 } else { 2 } else { 3 }");

    assert!(!faults.is_empty());
}

// ---------- for ----------

fn pat_ty(name: &str, ty: ast::TypeNode) -> Pat {
    Pat {
        ty: Some(ty),
        ..pat(name)
    }
}

#[test]
fn infinite_loop() {
    assert_parses("for { 1 }", loop_(vec![int(1)]));
}

#[test]
fn loop_with_empty_body() {
    assert_parses("for {}", loop_(vec![]));
}

#[test]
fn while_loop_condition() {
    assert_parses("for true { 1 }", while_(tru(), vec![int(1)]));
}

#[test]
fn while_condition_is_a_full_expression() {
    assert_parses(
        "for 1 + 2 < 4 { }",
        while_(bin(B::Lesser, bin(B::Add, int(1), int(2)), int(4)), vec![]),
    );
}

#[test]
fn foreach_with_one_variable() {
    assert_parses(
        "for x in 1 { 2 }",
        foreach(None, pat("x"), int(1), vec![int(2)]),
    );
}

#[test]
fn foreach_with_index_and_element() {
    assert_parses(
        "for i, x in 1 { 2 }",
        foreach(Some(pat("i")), pat("x"), int(1), vec![int(2)]),
    );
}

#[test]
fn foreach_collection_is_a_full_expression() {
    assert_parses(
        "for x in 1 .. 3 { }",
        foreach(None, pat("x"), bin(B::Range, int(1), int(3)), vec![]),
    );
    assert_parses(
        "for x in 1 + 2 { }",
        foreach(None, pat("x"), bin(B::Add, int(1), int(2)), vec![]),
    );
}

#[test]
fn foreach_collection_can_be_an_identifier() {
    assert_parses(
        "for x in items { }",
        foreach(None, pat("x"), var("items"), vec![]),
    );
}

#[test]
fn for_body_has_several_statements() {
    assert_parses("for {\n1\n2\n}", loop_(vec![int(1), int(2)]));
}

#[test]
fn for_nested_in_a_for() {
    assert_parses(
        "for true { for { 1 } }",
        while_(tru(), vec![loop_(vec![int(1)])]),
    );
}

#[test]
fn if_nested_in_a_for() {
    assert_parses(
        "for { if true { 1 } else { 2 } }",
        loop_(vec![if_(tru(), vec![int(1)], else_(vec![int(2)]))]),
    );
}

#[test]
fn for_nested_in_an_if() {
    assert_parses(
        "if true { for { 1 } }",
        if_(tru(), vec![loop_(vec![int(1)])], None),
    );
}

#[test]
fn statement_after_a_for_is_not_swallowed() {
    let parsed = parse_source("for { 1 }\n2");

    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(parsed.statements, vec![loop_(vec![int(1)]), int(2)]);
}

#[test]
fn foreach_without_a_body_is_a_fault() {
    let faults = faults("for x in 1");

    assert!(!faults.is_empty());
}

#[test]
fn for_without_anything_is_a_fault() {
    assert!(!faults("for").is_empty());
}

#[test]
fn unclosed_for_body_is_an_expected_token_fault() {
    let faults = faults("for { 1");

    assert!(
        faults
            .iter()
            .any(|f| matches!(f, FaultKind::ExpectedExactToken { .. })),
        "{faults:?}"
    );
}

#[test]
fn foreach_with_a_missing_element_after_the_comma_is_a_fault() {
    assert!(!faults("for i, in 1 { }").is_empty());
}

#[test]
fn bad_statement_in_a_for_body_does_not_hide_the_next_one() {
    let parsed = parse_source("for { 1 +\n2 }");

    assert!(!parsed.faults.is_empty());
    assert_eq!(parsed.statements, vec![loop_(vec![int(2)])]);
}

// ---------- for: known gaps ----------

#[test]
#[ignore = "`_` is lexed as an identifier, so foreach gives Variable(\"_\") instead of Discard"]
fn foreach_underscore_is_the_discard_pattern() {
    let Shape::For {
        kind: ForShape::Foreach { element, .. },
        ..
    } = single("for _ in 1 { }")
    else {
        panic!("expected a foreach");
    };

    assert_eq!(element.name, None);
}

#[test]
#[ignore = "try_bump_modifier peeks the `mut` token but never bumps it"]
fn foreach_element_can_be_mut() {
    assert_parses(
        "for mut x in 1 { }",
        foreach(
            None,
            Pat {
                modifier: ast::TypeModifier::Mut,
                ..pat("x")
            },
            int(1),
            vec![],
        ),
    );
}

#[test]
fn foreach_element_can_have_a_type() {
    assert_parses(
        "for x i32 in 1 { }",
        foreach(
            None,
            pat_ty(
                "x",
                ast::TypeNode::Internal(tokenizer::token::internal_type::InternalType::I32),
            ),
            int(1),
            vec![],
        ),
    );
}

#[test]
#[ignore = "an identifier condition is treated as a foreach header, its fault stops the while fallback"]
fn while_condition_can_be_an_identifier() {
    assert_parses("for running { 1 }", while_(var("running"), vec![int(1)]));
}
