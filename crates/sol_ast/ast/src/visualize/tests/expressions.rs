use super::*;

#[test]
fn literals_print_as_source_literals() {
    let mut b = Builder::new();
    let cases = vec![
        (Literal::Uint(7), "7"),
        (Literal::Int(-7), "-7"),
        (Literal::Float(1.0), "1.0"),
        (Literal::Float(0.5), "0.5"),
        (Literal::Bool(true), "true"),
        (Literal::Char('a'), "'a'"),
    ];

    for (literal, expected) in cases {
        let id = b.lit(literal);
        let stmt = b.expr_stmt(id, false);
        assert_eq!(b.print(vec![stmt]), expected);
    }
}

#[test]
fn string_and_char_escapes_use_the_tokenizer_escapes() {
    let mut b = Builder::new();
    let text = b.krate_str("a\"b\n\\");
    let string = b.lit(Literal::String(LiteralString::new(text)));
    let quote = b.lit(Literal::Char('\''));
    let s1 = b.expr_stmt(string, false);
    let s2 = b.expr_stmt(quote, false);

    assert_eq!(b.print(vec![s1, s2]), "\"a\\\"b\\n\\\\\"\n'\\''");
}

#[test]
fn nested_binary_operands_are_parenthesised() {
    let mut b = Builder::new();
    let (x, y, z) = (b.var("x"), b.var("y"), b.var("z"));
    let sum = b.binary(x, Add, y);
    let product = b.binary(sum, Mul, z);
    let stmt = b.expr_stmt(product, false);

    assert_eq!(b.print(vec![stmt]), "(x + y) * z");
}

#[test]
fn flat_binary_has_no_parentheses() {
    let mut b = Builder::new();
    let (x, y) = (b.var("x"), b.var("y"));
    let sum = b.binary(x, Add, y);
    let stmt = b.expr_stmt(sum, false);

    assert_eq!(b.print(vec![stmt]), "x + y");
}

#[test]
fn unary_operator_is_prefixed_and_wraps_operators() {
    let mut b = Builder::new();
    let (x, y) = (b.var("x"), b.var("y"));
    let sum = b.binary(x, Add, y);
    let not = b.expr(ExpressionKind::Unary {
        left: sum,
        operator: Spanned::new(crate::UnaryOperatorKind::Not, Span::new_error()),
    });
    let stmt = b.expr_stmt(not, false);

    assert_eq!(b.print(vec![stmt]), "!(x + y)");
}

#[test]
fn call_prints_arguments_and_optional_callee() {
    let mut b = Builder::new();
    let (one, two, recv) = (
        Argument::new(b.uint(1)),
        Argument::new(b.uint(2)),
        Argument::new(b.var("obj")),
    );
    let name = b.ident("add");
    let plain = b.expr(ExpressionKind::Call {
        name: name.clone(),
        generics: Arr::new(),
        args: Arr::from_vec(vec![one, two]),
        callee: None,
    });
    let method = b.expr(ExpressionKind::Call {
        name,
        generics: Arr::new(),
        args: Arr::new(),
        callee: Some(recv.value),
    });
    let s1 = b.expr_stmt(plain, false);
    let s2 = b.expr_stmt(method, false);

    assert_eq!(b.print(vec![s1, s2]), "add(1, 2)\nobj.add()");
}

#[test]
fn id_missing_from_the_arena_prints_a_marker_instead_of_panicking() {
    let b = Builder::new();
    let stmt_id = {
        let mut other = Builder::new();
        let e = other.uint(1);
        let _ = other.expr_stmt(e, false);
        other.expr_stmt(e, false)
    };

    let printed = b.print(vec![stmt_id]);

    assert!(printed.contains("unprinted: missing"), "{printed}");
}

#[test]
fn compound_assign_prints_as_the_desugared_binary() {
    // `a += 1` is `a = a + 1` in the tree, and that is what is printed
    let mut b = Builder::new();
    let (a1, a2, one) = (b.var("a"), b.var("a"), b.uint(1));
    let sum = b.binary(a2, Add, one);
    let stmt = b.stmt(StatementKind::Assign {
        left: a1,
        operator: AssignOperator::Assign,
        right: sum,
    });

    assert_eq!(b.print(vec![stmt]), "a = a + 1");
}

#[test]
fn assign_operators_map_to_their_binary_operator() {
    use crate::BinaryOperatorKind as Binary;
    assert_eq!(AssignOperator::Assign.binary_operator(), None);
    assert_eq!(AssignOperator::Add.binary_operator(), Some(Binary::Add));
    assert_eq!(AssignOperator::Rem.binary_operator(), Some(Binary::Rem));
    assert_eq!(
        AssignOperator::ShiftRight.binary_operator(),
        Some(Binary::ShiftRight)
    );
    for op in [
        AssignOperator::Add,
        AssignOperator::Sub,
        AssignOperator::Mul,
        AssignOperator::Div,
        AssignOperator::And,
        AssignOperator::Or,
    ] {
        // `+=` is the binary operator's symbol followed by `=`
        let binary = op.binary_operator().expect("compound");
        assert_eq!(op.as_str(), format!("{}=", binary.as_str()));
    }
}

#[test]
fn the_none_expression_prints_as_empty_parentheses() {
    let mut b = Builder::new();
    let none = b.expr(ExpressionKind::None);
    let statement = b.expr_stmt(none, false);

    let printed = b.print(vec![statement]);
    assert_eq!(printed, "()");
    assert!(!printed.contains("unprinted"));
}

#[test]
fn a_struct_literal_in_an_if_head_gets_parentheses() {
    let mut b = Builder::new();
    let left = b.var("a");
    let right = b.point();
    let condition = b.binary(left, Add, right);
    let statement = b.if_with(condition);

    assert_eq!(b.print(vec![statement]), "if (a + Point{x: 1}) {}");
}

#[test]
fn a_struct_literal_alone_in_a_head_gets_parentheses() {
    let mut b = Builder::new();
    let condition = b.point();
    let statement = b.if_with(condition);

    assert_eq!(b.print(vec![statement]), "if (Point{x: 1}) {}");
}

#[test]
fn a_head_without_a_struct_literal_has_no_parentheses() {
    let mut b = Builder::new();
    let left = b.var("a");
    let right = b.var("b");
    let condition = b.binary(left, Add, right);
    let statement = b.if_with(condition);

    assert_eq!(b.print(vec![statement]), "if a + b {}");
}

#[test]
fn a_struct_literal_inside_call_arguments_needs_no_parentheses() {
    let mut b = Builder::new();
    let point = b.point();
    let name = b.ident("make");
    let call = b.expr(ExpressionKind::Call {
        name,
        args: Arr::from_vec(vec![Argument::new(point)]),
        generics: Arr::new(),
        callee: None,
    });
    let statement = b.if_with(call);

    assert_eq!(b.print(vec![statement]), "if make(Point{x: 1}) {}");
}

#[test]
fn the_while_and_foreach_heads_and_the_match_subject_get_parentheses() {
    let mut b = Builder::new();

    let condition = b.point();
    let body = b.body(vec![]);
    let looped = b.expr(ExpressionKind::For(crate::For {
        label: None,
        kind: crate::ForKind::While(condition),
        body,
        limit: None,
    }));
    let looped = b.expr_stmt(looped, false);

    let collection = b.point();
    let element = crate::DeclarePattern {
        kind: DeclareKind::Variable(b.ident("item")),
        ty: None,
        modifier: TypeModifier::Immut,
    };
    let body = b.body(vec![]);
    let each = b.expr(ExpressionKind::For(crate::For {
        label: None,
        kind: crate::ForKind::Foreach {
            index: None,
            element,
            collection,
        },
        body,
        limit: None,
    }));
    let each = b.expr_stmt(each, false);

    let subject = b.point();
    let matched = b.expr(ExpressionKind::Match(crate::Match {
        subject,
        arms: Arr::new(),
    }));
    let matched = b.expr_stmt(matched, false);

    assert_eq!(
        b.print(vec![looped, each, matched]),
        "for (Point{x: 1}) {}\nfor item in (Point{x: 1}) {}\nmatch (Point{x: 1}) {}"
    );
}
