use super::*;

#[test]
fn break_continue_and_return() {
    let mut b = Builder::new();
    let (brk, cont) = (
        b.expr(ExpressionKind::Break {
            label: None,
            value: None,
        }),
        b.expr(ExpressionKind::Continue { label: None }),
    );
    let bare = b.expr(ExpressionKind::Return(None));
    let one = b.uint(1);
    let valued = b.expr(ExpressionKind::Return(Some(one)));
    let stmts: Vec<_> = [brk, cont, bare, valued]
        .into_iter()
        .map(|e| b.expr_stmt(e, false))
        .collect();

    assert_eq!(b.print(stmts), "break\ncontinue\nreturn\nreturn 1");
}

#[test]
fn expression_statement_keeps_its_semicolon() {
    let mut b = Builder::new();
    let one = b.uint(1);
    let stmt = b.expr_stmt(one, true);

    assert_eq!(b.print(vec![stmt]), "1;");
}

#[test]
fn assign_statement() {
    let mut b = Builder::new();
    let (x, one) = (b.var("x"), b.uint(1));
    let stmt = b.stmt(StatementKind::Assign {
        left: x,
        operator: AssignOperator::Assign,
        right: one,
    });

    assert_eq!(b.print(vec![stmt]), "x = 1");
}

#[test]
fn declare_variants() {
    let mut b = Builder::new();
    let ty = b.internal(InternalType::U8);
    let mut declares = vec![];
    for (name, modifier, is_public, ty) in [
        ("a", TypeModifier::Immut, false, None),
        ("b", TypeModifier::Mut, false, None),
        ("c", TypeModifier::Comptime, false, None),
        ("d", TypeModifier::Immut, true, None),
        ("e", TypeModifier::Mut, false, Some(ty)),
    ] {
        let ident = b.ident(name);
        let value = b.uint(1);
        let declare = Declare::new(DeclareKind::Variable(ident), value)
            .apply_modifier(modifier)
            .apply_visibility(if is_public {
                Visibility::Pub
            } else {
                Visibility::Private
            })
            .apply_type(ty);

        declares.push(b.stmt(StatementKind::Declare(declare)));
    }

    assert_eq!(
        b.print(declares),
        "a := 1\nmut b := 1\nconst c := 1\npub d := 1\nmut e u8 := 1"
    );
}

#[test]
fn empty_body_prints_empty_braces() {
    let mut b = Builder::new();
    let body = b.body(vec![]);
    let node = b.expr(ExpressionKind::Body(body));
    let stmt = b.expr_stmt(node, false);

    assert_eq!(b.print(vec![stmt]), "{}");
}

#[test]
fn body_indents_its_statements() {
    let mut b = Builder::new();
    let (one, two) = (b.uint(1), b.uint(2));
    let (s1, s2) = (b.expr_stmt(one, false), b.expr_stmt(two, false));
    let body = b.body(vec![s1, s2]);
    let node = b.expr(ExpressionKind::Body(body));
    let stmt = b.expr_stmt(node, false);

    assert_eq!(b.print(vec![stmt]), "{\n    1\n    2\n}");
}

#[test]
fn if_else_if_else_chain() {
    let mut b = Builder::new();
    let (c1, c2) = (b.var("a"), b.var("b"));
    let (then, mid, last) = (b.body(vec![]), b.body(vec![]), b.body(vec![]));
    let node = b.expr(ExpressionKind::If(If {
        condition: c1,
        then,
        branch: Some(IfBranch::If(Box::new(If {
            condition: c2,
            then: mid,
            branch: Some(IfBranch::Else(last)),
        }))),
    }));
    let stmt = b.expr_stmt(node, false);

    assert_eq!(b.print(vec![stmt]), "if a {} else if b {} else {}");
}

#[test]
fn nested_blocks_indent_one_level_per_depth() {
    let mut b = Builder::new();
    let one = b.uint(1);
    let inner_stmt = b.expr_stmt(one, false);
    let inner = b.body(vec![inner_stmt]);
    let cond = b.var("a");
    let node = b.expr(ExpressionKind::If(If {
        condition: cond,
        then: inner,
        branch: None,
    }));
    let outer_stmt = b.expr_stmt(node, false);
    let outer = b.body(vec![outer_stmt]);
    let outer_node = b.expr(ExpressionKind::Body(outer));
    let stmt = b.expr_stmt(outer_node, false);

    assert_eq!(b.print(vec![stmt]), "{\n    if a {\n        1\n    }\n}");
}

#[test]
fn break_and_continue_print_their_label_and_value() {
    let mut b = Builder::new();
    let outer = b.lifetime("outer");
    let one = b.uint(1);
    let nodes = [
        ExpressionKind::Break {
            label: Some(outer.clone()),
            value: None,
        },
        ExpressionKind::Break {
            label: None,
            value: Some(one),
        },
        ExpressionKind::Break {
            label: Some(outer.clone()),
            value: Some(one),
        },
        ExpressionKind::Continue { label: Some(outer) },
    ];
    let stmts: Vec<_> = nodes
        .into_iter()
        .map(|kind| {
            let node = b.expr(kind);
            b.expr_stmt(node, false)
        })
        .collect();

    assert_eq!(
        b.print(stmts),
        "break 'outer\nbreak 1\nbreak 'outer 1\ncontinue 'outer"
    );
}

#[test]
fn a_labeled_loop_prints_its_label_in_front() {
    let mut b = Builder::new();
    let body = b.body(vec![]);
    let label = Some(b.lifetime("outer"));
    let node = b.expr(ExpressionKind::For(crate::For {
        label,
        kind: crate::ForKind::Loop,
        body,
        limit: None,
    }));
    let stmt = b.expr_stmt(node, false);

    assert_eq!(b.print(vec![stmt]), "'outer: for {}");
}

#[test]
fn a_labeled_block_prints_label_and_body() {
    let mut b = Builder::new();
    let one = b.uint(1);
    let inner = b.expr_stmt(one, false);
    let body = b.body(vec![inner]);
    let label = b.lifetime("search");
    let node = b.expr(ExpressionKind::Labeled { label, body });
    let stmt = b.expr_stmt(node, false);

    assert_eq!(b.print(vec![stmt]), "'search: {\n    1\n}");
}

#[test]
fn compound_assignment_keeps_its_operator() {
    let cases = [
        (AssignOperator::Assign, "x = 1"),
        (AssignOperator::Add, "x += 1"),
        (AssignOperator::ShiftLeft, "x <<= 1"),
        (AssignOperator::Xor, "x ^= 1"),
    ];

    for (operator, expected) in cases {
        let mut b = Builder::new();
        let (x, one) = (b.var("x"), b.uint(1));
        let stmt = b.stmt(StatementKind::Assign {
            left: x,
            operator,
            right: one,
        });

        assert_eq!(b.print(vec![stmt]), expected);
    }
}

#[test]
fn a_declare_prints_its_visibility() {
    let mut b = Builder::new();
    let mut declares = vec![];
    for visibility in [
        Visibility::Private,
        Visibility::Pub,
        Visibility::PubCrate,
        Visibility::PubThis,
    ] {
        let ident = b.ident("x");
        let value = b.uint(1);
        let declare =
            Declare::new(DeclareKind::Variable(ident), value).apply_visibility(visibility);
        declares.push(b.stmt(StatementKind::Declare(declare)));
    }

    assert_eq!(
        b.print(declares),
        "x := 1\npub x := 1\npub(crate) x := 1\npub(this) x := 1"
    );
}

#[test]
fn tuple_destructuring_keeps_the_type_of_every_item() {
    let mut b = Builder::new();
    let first = b.ident("a");
    let second = b.ident("b");
    let third = b.ident("c");
    let int = b.internal(InternalType::I32);
    let byte = b.internal(InternalType::U8);

    let nested = crate::DeclarePattern {
        kind: DeclareKind::Tuple(Arr::from_vec(vec![crate::DeclarePattern {
            kind: DeclareKind::Variable(third),
            ty: Some(byte),
            modifier: TypeModifier::Immut,
        }])),
        ty: None,
        modifier: TypeModifier::Immut,
    };
    let pattern = crate::DeclarePattern {
        kind: DeclareKind::Tuple(Arr::from_vec(vec![
            crate::DeclarePattern {
                kind: DeclareKind::Variable(first),
                ty: Some(int),
                modifier: TypeModifier::Mut,
            },
            crate::DeclarePattern {
                kind: DeclareKind::Variable(second),
                ty: None,
                modifier: TypeModifier::Immut,
            },
            nested,
        ])),
        ty: None,
        modifier: TypeModifier::Immut,
    };

    let value = b.uint(1);
    let mut declare = Declare::new(DeclareKind::Discard, value);
    declare.pattern = pattern;
    let statement = b.stmt(StatementKind::Declare(declare));

    assert_eq!(b.print(vec![statement]), "(mut a i32, b, (c u8)) := 1");
}

#[test]
fn a_return_statement_without_a_value_has_no_trailing_space() {
    let mut b = Builder::new();
    let bare = b.stmt(StatementKind::Return { value: None });
    let one = b.uint(1);
    let valued = b.stmt(StatementKind::Return { value: Some(one) });

    assert_eq!(b.print(vec![bare, valued]), "return\nreturn 1");
}
