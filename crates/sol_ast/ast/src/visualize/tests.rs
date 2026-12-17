use tokenizer::token::{Ident, Literal, LiteralString, internal_type::InternalType};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::{FileId, Span},
};

use crate::{
    Argument, Body, BodyId, Crate, Declare, DeclareKind, Expression, ExpressionId, ExpressionKind,
    File, Function, FunctionKind, If, IfBranch, Import, ImportItem, ImportRoot, ImportTarget,
    InnerFunctionSignature, Mutable, Parameter, Spanned, Statement, StatementId, StatementKind,
    ThisType, TypeModifier, TypeNode, Visibility,
    visualize::{crate_to_code, file_to_code},
};

/// Builds small trees by hand.
struct Builder {
    krate: Crate,
    factory: SharedStrFactory,
}

impl Builder {
    fn new() -> Self {
        Self {
            krate: Crate::default(),
            factory: SharedStrFactory::new(),
        }
    }

    fn ident(&mut self, name: &str) -> Ident {
        Ident::new(&mut self.factory, name, Span::new_error())
    }

    fn expr(&mut self, kind: ExpressionKind) -> ExpressionId {
        self.krate
            .expressions
            .alloc(Expression::new(kind, Span::new_error()))
    }

    fn lit(&mut self, literal: Literal) -> ExpressionId {
        self.expr(ExpressionKind::Literal(literal))
    }

    fn uint(&mut self, value: u64) -> ExpressionId {
        self.lit(Literal::Uint(u128::from(value)))
    }

    fn var(&mut self, name: &str) -> ExpressionId {
        let ident = self.ident(name);
        self.expr(ExpressionKind::Binding(crate::VariablePattern::Variable(
            ident,
        )))
    }

    fn binary(
        &mut self,
        left: ExpressionId,
        op: crate::BinaryOperatorKind,
        right: ExpressionId,
    ) -> ExpressionId {
        self.expr(ExpressionKind::Binary {
            left,
            operator: Spanned::new(op, Span::new_error()),
            right,
        })
    }

    fn stmt(&mut self, kind: StatementKind) -> StatementId {
        self.krate
            .statements
            .alloc(Statement::new(kind, Span::new_error()))
    }

    fn expr_stmt(&mut self, value: ExpressionId, ends_semicolon: bool) -> StatementId {
        self.stmt(StatementKind::Expression {
            value,
            ends_semicolon,
        })
    }

    fn body(&mut self, statements: Vec<StatementId>) -> BodyId {
        self.krate.bodies.alloc_new(|id| Body {
            id,
            span: Span::new_error(),
            statements: Arr::from_vec(statements),
        })
    }

    fn internal(&mut self, ty: InternalType) -> TypeNode {
        TypeNode::Internal(ty)
    }

    fn file(&self, imports: Vec<Import>, items: Vec<StatementId>) -> File {
        File {
            id: FileId::ERROR,
            imports: Arr::from_vec(imports),
            items: Arr::from_vec(items),
        }
    }

    fn print(&self, items: Vec<StatementId>) -> String {
        file_to_code(&self.krate, &self.file(vec![], items))
    }

    /// `import <root>.<segments>`, the package name is the last segment.
    fn package_import(&mut self, root: ImportRoot, segments: &[&str]) -> Import {
        let name = self.ident(segments.last().expect("segments"));
        self.import(root, segments, ImportTarget::Package { name })
    }

    fn import(&mut self, root: ImportRoot, segments: &[&str], target: ImportTarget) -> Import {
        let segments: Vec<Ident> = segments.iter().map(|s| self.ident(s)).collect();
        Import {
            root,
            segments: Arr::from_vec(segments),
            target,
            alias: None,
            span: Span::new_error(),
        }
    }
}

use crate::BinaryOperatorKind::{Add, Mul};

// ---------- expressions ----------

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
fn break_continue_and_return() {
    let mut b = Builder::new();
    let (brk, cont) = (
        b.expr(ExpressionKind::Break),
        b.expr(ExpressionKind::Continue),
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

// ---------- statements ----------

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
        right: one,
    });

    assert_eq!(b.print(vec![stmt]), "x = 1");
}

#[test]
fn compound_assign_prints_as_the_desugared_binary() {
    // `a += 1` is `a = a + 1` in the tree, and that is what is printed
    let mut b = Builder::new();
    let (a1, a2, one) = (b.var("a"), b.var("a"), b.uint(1));
    let sum = b.binary(a2, Add, one);
    let stmt = b.stmt(StatementKind::Assign {
        left: a1,
        right: sum,
    });

    assert_eq!(b.print(vec![stmt]), "a = a + 1");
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
            .apply_ispublic(is_public)
            .apply_type(ty);

        declares.push(b.stmt(StatementKind::Declare(declare)));
    }

    assert_eq!(
        b.print(declares),
        "a := 1\nmut b := 1\nconst c := 1\npub d := 1\nmut e u8 := 1"
    );
}

// ---------- bodies, if, functions ----------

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

fn function(
    b: &mut Builder,
    kind: FunctionKind,
    params: Vec<(bool, &str, InternalType)>,
    ret: Option<InternalType>,
    body: Vec<StatementId>,
) -> StatementId {
    let parameter: Vec<Parameter> = params
        .into_iter()
        .map(|(is_mut, name, ty)| {
            let mutable = if is_mut { Mutable::Mut } else { Mutable::Immut };
            Parameter {
                mutable,
                name: b.ident(name),
                ty: b.internal(ty),
                default: None,
            }
        })
        .collect();
    let return_type = b.internal(ret.unwrap_or(InternalType::None));
    let name = b.ident("add");
    let body = b.body(body);
    let id = b.krate.functions.alloc(Function {
        signature: InnerFunctionSignature {
            span: Span::new_error(),
            name,
            kind,
            return_type,
            generics: Arr::new(),
            modifier: TypeModifier::Mut,
            parameters: Arr::from_vec(parameter),
            visibility: Visibility::default(),
        }
        .into(),
        body,
    });
    b.stmt(StatementKind::Function(id))
}

#[test]
fn function_with_params_return_type_and_body() {
    let mut b = Builder::new();
    let (x, y) = (b.var("a"), b.var("b"));
    let sum = b.binary(x, Add, y);
    let ret = b.expr(ExpressionKind::Return(Some(sum)));
    let body = vec![b.expr_stmt(ret, false)];
    let stmt = function(
        &mut b,
        FunctionKind::Normal,
        vec![
            (false, "a", InternalType::I32),
            (true, "b", InternalType::I32),
        ],
        Some(InternalType::I32),
        body,
    );

    assert_eq!(
        b.print(vec![stmt]),
        "add(a i32, mut b i32) i32 {\n    return a + b\n}"
    );
}

#[test]
fn function_without_return_type_or_params() {
    let mut b = Builder::new();
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);

    assert_eq!(b.print(vec![stmt]), "add() none {}");
}

#[test]
fn method_prints_receiver_type_and_this_flags() {
    let cases = [
        (ThisType::NONE, "i32::add(a u8) none {}"),
        (ThisType::HAS_THIS, "i32::add(this, a u8) none {}"),
        (
            ThisType::HAS_THIS | ThisType::HAS_MUT,
            "i32::add(mut this, a u8) none {}",
        ),
        (
            ThisType::HAS_THIS | ThisType::HAS_REF,
            "i32::add(&this, a u8) none {}",
        ),
        (
            ThisType::HAS_THIS | ThisType::HAS_REF | ThisType::HAS_MUT,
            "i32::add(&mut this, a u8) none {}",
        ),
    ];

    for (this, expected) in cases {
        let mut b = Builder::new();
        let ty = b.internal(InternalType::I32);
        let stmt = function(
            &mut b,
            FunctionKind::Method { ty, this },
            vec![(false, "a", InternalType::U8)],
            None,
            vec![],
        );

        assert_eq!(b.print(vec![stmt]), expected);
    }
}

// ---------- imports and files ----------

#[test]
fn imports_print_before_items_one_per_line() {
    let mut b = Builder::new();
    let first = b.package_import(ImportRoot::Crate, &["net"]);
    let ext = b.ident("ext");
    let second = b.package_import(ImportRoot::External(ext), &["a", "b"]);
    let one = b.uint(1);
    let item = b.expr_stmt(one, false);
    let file = b.file(vec![first, second], vec![item]);

    assert_eq!(
        file_to_code(&b.krate, &file),
        "import crate.net\nimport ext.a.b\n1"
    );
}

#[test]
fn import_items_glob_local_and_alias() {
    let mut b = Builder::new();
    let (a, c, d) = (b.ident("a"), b.ident("c"), b.ident("d"));
    let items = b.import(
        ImportRoot::Crate,
        &["net"],
        ImportTarget::Items {
            this: true,
            items: Arr::from_vec(vec![
                ImportItem {
                    name: a,
                    alias: None,
                },
                ImportItem {
                    name: c,
                    alias: Some(d),
                },
            ]),
        },
    );
    let glob = b.import(ImportRoot::Crate, &["net"], ImportTarget::Glob);
    let local = b.package_import(ImportRoot::Local { up: 0 }, &["net"]);
    let mut aliased = b.package_import(ImportRoot::Crate, &["net"]);
    aliased.alias = Some(b.ident("n"));
    let file = b.file(vec![items, glob, local, aliased], vec![]);

    assert_eq!(
        file_to_code(&b.krate, &file),
        "import crate.net.{this, a, c as d}\nimport crate.net.*\nimport .net\nimport crate.net as n\n"
    );
}

#[test]
fn import_statement_in_items_is_not_printed_twice() {
    let mut b = Builder::new();
    let import = b.package_import(ImportRoot::Crate, &["net"]);
    let marker = b.stmt(StatementKind::Import);
    let file = b.file(vec![import], vec![marker]);

    assert_eq!(file_to_code(&b.krate, &file), "import crate.net\n");
}

#[test]
fn crate_to_code_labels_the_package_and_file() {
    let mut b = Builder::new();
    let one = b.uint(1);
    let item = b.expr_stmt(one, false);
    let file = b.file(vec![], vec![item]);
    let package = b.krate.packages.iter().next().expect("default package").0;
    b.krate.packages.force_get_mut(package).files = Arr::from_vec(vec![file]);

    let printed = crate_to_code(&b.krate);

    assert!(printed.starts_with("// package ."), "{printed}");
    assert!(printed.contains("// file "), "{printed}");
    assert!(printed.contains("\n1\n"), "{printed}");
}

impl Builder {
    fn krate_str(&mut self, text: &str) -> utils::collections::shared_str::SharedStr {
        self.factory.get_shared_str(text)
    }
}
