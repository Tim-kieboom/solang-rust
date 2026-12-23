use tokenizer::token::{DocKind, Ident, Literal, LiteralString, internal_type::InternalType};
use utils::{
    collections::{
        array::Arr,
        shared_str::{SharedStr, SharedStrFactory},
    },
    span::{FileId, Span},
};

use crate::{
    Argument, AssignOperator, Attribute, Body, BodyId, Crate, Declare, DeclareKind, Expression,
    ExpressionId, ExpressionKind, File, Function, FunctionKind, Generic, GenericType,
    GenericTypeKind, If, IfBranch, Import, ImportItem, ImportRoot, ImportTarget,
    InnerFunctionSignature, Lifetime, LifetimeParameter, Mutable, Parameter, Spanned, Statement,
    StatementId, StatementKind, StructDeclaration, StructField, ThisType, TypeModifier, TypeNode,
    Visibility,
    visualize::{Visualize, Visualizer, crate_to_code, file_to_code},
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
            attributes: Arr::new(),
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
            attributes: Default::default(),
            visibility: Visibility::Private,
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
        operator: AssignOperator::Assign,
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
        operator: AssignOperator::Assign,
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
    function_with_visibility(b, kind, params, ret, body, Visibility::default())
}

fn function_with_visibility(
    b: &mut Builder,
    kind: FunctionKind,
    params: Vec<(bool, &str, InternalType)>,
    ret: Option<InternalType>,
    body: Vec<StatementId>,
    visibility: Visibility,
) -> StatementId {
    let parameter: Vec<Parameter> = params
        .into_iter()
        .map(|(is_mut, name, ty)| {
            let mutable = if is_mut { Mutable::Mut } else { Mutable::Immut };
            Parameter {
                attributes: Arr::new(),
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
            contracts: Arr::new(),
            span: Span::new_error(),
            attributes: Arr::new(),
            lifetimes: Arr::new(),
            name,
            kind,
            return_type,
            generics: Arr::new(),
            modifier: TypeModifier::Mut,
            is_async: false,
            parameters: Arr::from_vec(parameter),
            visibility,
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
            FunctionKind::Method {
                ty,
                this: this.to_parameter_this(None),
            },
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
fn a_visibility_prints_in_front_of_the_import() {
    let mut b = Builder::new();
    let mut imports = vec![];
    for visibility in [
        Visibility::Private,
        Visibility::Pub,
        Visibility::PubCrate,
        Visibility::PubThis,
    ] {
        let mut import = b.package_import(ImportRoot::Crate, &["net"]);
        import.visibility = visibility;
        imports.push(import);
    }

    let mut glob = b.import(ImportRoot::Crate, &["net"], ImportTarget::Glob);
    glob.visibility = Visibility::Pub;
    imports.push(glob);

    let mut aliased = b.package_import(ImportRoot::Local { up: 0 }, &["net"]);
    aliased.visibility = Visibility::PubCrate;
    aliased.alias = Some(b.ident("n"));
    imports.push(aliased);

    let file = b.file(imports, vec![]);
    assert_eq!(
        file_to_code(&b.krate, &file),
        "import crate.net\npub import crate.net\npub(crate) import crate.net\npub(this) import crate.net\npub import crate.net.*\npub(crate) import .net as n\n"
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

// ---------- lifetimes, labels, attributes, compound assignment ----------

impl Builder {
    fn lifetime(&mut self, name: &str) -> Lifetime {
        Lifetime::new(self.ident(name))
    }

    fn type_text(&self, ty: &TypeNode) -> String {
        use crate::visualize::{Visualize, Visualizer};
        let mut visualizer = Visualizer::new(&self.krate);
        ty.visualize(&mut visualizer);
        visualizer.finish()
    }

    /// Replaces the signature of the function behind `statement` after `edit` changed a copy of it.
    fn edit_signature(
        &mut self,
        statement: StatementId,
        edit: impl FnOnce(&mut Builder, &mut InnerFunctionSignature),
    ) {
        let Ok(StatementKind::Function(id)) =
            self.krate.statements.get(statement).map(|s| s.kind.clone())
        else {
            panic!("not a function statement");
        };

        let mut signature = (*self.krate.functions.force_get_mut(id).signature).clone();
        edit(self, &mut signature);
        self.krate.functions.force_get_mut(id).signature = signature.into();
    }
}

#[test]
fn references_print_their_lifetime() {
    let mut b = Builder::new();
    let int = b.internal(InternalType::Int);
    let (a, anonymous) = (b.lifetime("a"), b.lifetime("_"));
    let reference = |lifetime, mutable| TypeNode::Ref {
        lifetime,
        mutable,
        inner: Box::new(TypeNode::Internal(InternalType::Int)),
    };

    assert_eq!(b.type_text(&reference(None, false)), "&int");
    assert_eq!(b.type_text(&reference(Some(a.clone()), false)), "&'a int");
    assert_eq!(b.type_text(&reference(Some(a), true)), "&'a mut int");
    assert_eq!(b.type_text(&reference(Some(anonymous), false)), "&'_ int");
    assert_eq!(b.type_text(&int), "int");
}

#[test]
fn slices_print_their_lifetime() {
    let mut b = Builder::new();
    let a = b.lifetime("a");
    let slice = |kind, lifetime| TypeNode::Array {
        kind,
        lifetime,
        element: Box::new(TypeNode::Internal(InternalType::U8)),
    };

    use crate::ArrayKind::{MutRefSlice, RefSlice};
    assert_eq!(b.type_text(&slice(RefSlice, None)), "[&]u8");
    assert_eq!(b.type_text(&slice(MutRefSlice, None)), "[&mut]u8");
    assert_eq!(b.type_text(&slice(RefSlice, Some(a.clone()))), "[&'a]u8");
    assert_eq!(b.type_text(&slice(MutRefSlice, Some(a))), "[&'a mut]u8");
}

#[test]
fn generic_type_prints_lifetime_arguments_first() {
    let mut b = Builder::new();
    let (a, anonymous) = (b.lifetime("a"), b.lifetime("_"));
    let generic = |lifetimes: Vec<Lifetime>, args: Vec<TypeNode>| TypeNode::Generic {
        name: SharedStr::new("Entry"),
        args: lifetimes
            .into_iter()
            .map(GenericTypeKind::Lifetime)
            .chain(args.into_iter().map(GenericTypeKind::Type))
            .collect(),
    };
    let int = TypeNode::Internal(InternalType::Int);

    assert_eq!(
        b.type_text(&generic(vec![], vec![int.clone()])),
        "Entry<int>"
    );
    assert_eq!(b.type_text(&generic(vec![a.clone()], vec![])), "Entry<'a>");
    assert_eq!(
        b.type_text(&generic(vec![a, anonymous], vec![int])),
        "Entry<'a, '_, int>"
    );
}

#[test]
fn function_generics_print_lifetimes_before_type_parameters() {
    let mut b = Builder::new();
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);
    b.edit_signature(stmt, |b, signature| {
        let (a, outlived) = (b.lifetime("a"), b.lifetime("a"));
        let second = b.lifetime("b");
        signature.lifetimes = Arr::from_vec(vec![
            LifetimeParameter::new(a),
            LifetimeParameter {
                lifetime: second,
                outlives: Arr::from_vec(vec![outlived]),
            },
        ]);
        signature.generics = Arr::from_vec(vec![Generic::Type(GenericType {
            name: b.ident("T"),
            bounds: Arr::from_vec(vec![TypeNode::Custom(SharedStr::new("Display"))]),
            lifetime_bounds: Arr::from_vec(vec![b.lifetime("a")]),
            default: None,
        })]);
    });

    assert_eq!(
        b.print(vec![stmt]),
        "add<'a, 'b: 'a, T: Display + 'a>() none {}"
    );
}

#[test]
fn a_type_parameter_with_only_a_lifetime_bound_prints_it() {
    let mut b = Builder::new();
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);
    b.edit_signature(stmt, |b, signature| {
        signature.generics = Arr::from_vec(vec![Generic::Type(GenericType {
            name: b.ident("T"),
            bounds: Arr::new(),
            lifetime_bounds: Arr::from_vec(vec![b.lifetime("static")]),
            default: None,
        })]);
    });

    assert_eq!(b.print(vec![stmt]), "add<T: 'static>() none {}");
}

#[test]
fn this_parameter_prints_its_lifetime() {
    let cases = [
        (
            ThisType::HAS_THIS | ThisType::HAS_REF,
            "i32::add(&'a this) none {}",
        ),
        (
            ThisType::HAS_THIS | ThisType::HAS_REF | ThisType::HAS_MUT,
            "i32::add(&'a mut this) none {}",
        ),
    ];

    for (this, expected) in cases {
        let mut b = Builder::new();
        let ty = b.internal(InternalType::I32);
        let this_lifetime = Some(b.lifetime("a"));
        let this = this.to_parameter_this(this_lifetime);
        let kind = FunctionKind::Method { ty, this };
        let stmt = function(&mut b, kind, vec![], None, vec![]);

        assert_eq!(b.print(vec![stmt]), expected);
    }
}

#[test]
fn lifetime_helpers_know_static_and_anonymous() {
    let mut b = Builder::new();
    let (named, fixed, anonymous) = (b.lifetime("a"), b.lifetime("static"), b.lifetime("_"));

    assert!(!named.is_static() && !named.is_anonymous());
    assert!(fixed.is_static() && !fixed.is_anonymous());
    assert!(anonymous.is_anonymous() && !anonymous.is_static());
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

fn plain_attribute(b: &mut Builder, name: &str, arguments: Option<Vec<&str>>) -> Attribute {
    let mut attribute = Attribute::new(SharedStr::new(name), Span::new_error());
    attribute.arguments = arguments.map(|names| {
        let tokens = names
            .into_iter()
            .map(|argument| {
                let ident = b.ident(argument);
                tokenizer::token::Token::new(
                    tokenizer::token::TokenKind::Ident(ident),
                    Span::new_error(),
                )
            })
            .collect();
        Arr::from_vec(tokens)
    });
    attribute
}

#[test]
fn attributes_print_in_front_of_a_function_on_their_own_lines() {
    let mut b = Builder::new();
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);
    let inline = plain_attribute(&mut b, "inline", None);
    let conditional = plain_attribute(&mut b, "if", Some(vec!["test"]));
    let doc = Attribute::doc(SharedStr::new("adds"), DocKind::Node, Span::new_error());
    b.edit_signature(stmt, |_, signature| {
        signature.attributes = Arr::from_vec(vec![inline, conditional, doc]);
    });

    assert_eq!(
        b.print(vec![stmt]),
        "#[inline]\n#[if(test)]\n#[doc(\"adds\")]\nadd() none {}"
    );
}

#[test]
fn a_file_prints_its_inner_attributes_first() {
    let mut b = Builder::new();
    let one = b.uint(1);
    let stmt = b.expr_stmt(one, false);
    let mut file = b.file(vec![], vec![stmt]);
    let conditional = plain_attribute(&mut b, "if", Some(vec!["test"]));
    let mut inner = Attribute::doc(SharedStr::new("module"), DocKind::Inner, Span::new_error());
    inner.kind = DocKind::Inner;
    let mut gated = conditional;
    gated.kind = DocKind::Inner;
    file.attributes = Arr::from_vec(vec![gated, inner]);

    assert_eq!(
        file_to_code(&b.krate, &file),
        "#![if(test)]\n#![doc(\"module\")]\n1"
    );
}

#[test]
fn struct_fields_print_their_attributes() {
    let mut b = Builder::new();
    let display = plain_attribute(&mut b, "display", None);
    let field = StructField {
        attributes: Arr::from_vec(vec![display]),
        visibility: Visibility::Private,
        write_visibility: Visibility::Private,
        name: b.ident("a"),
        ty: TypeNode::Internal(InternalType::Int),
        default: None,
    };
    let declaration = StructDeclaration {
        semantics: crate::Semantics::Value,
        attributes: Arr::new(),
        visibility: Visibility::Private,
        name: b.ident("S"),
        lifetimes: Arr::new(),
        generics: Arr::new(),
        view: false,
        fields: Arr::from_vec(vec![field]),
        holds: Arr::new(),
        invariants: Arr::new(),
    };
    let stmt = b.stmt(StatementKind::Struct(declaration));

    assert_eq!(
        b.print(vec![stmt]),
        "struct S(\n    #[display]\n    a int,\n)"
    );
}

#[test]
fn a_struct_prints_lifetime_parameters_and_reference_fields() {
    let mut b = Builder::new();
    let (declared, used) = (b.lifetime("a"), b.lifetime("a"));
    let field = StructField {
        attributes: Arr::new(),
        visibility: Visibility::Private,
        write_visibility: Visibility::Private,
        name: b.ident("data"),
        ty: TypeNode::Array {
            kind: crate::ArrayKind::RefSlice,
            lifetime: Some(used),
            element: Box::new(TypeNode::Internal(InternalType::U8)),
        },
        default: None,
    };
    let declaration = StructDeclaration {
        semantics: crate::Semantics::Value,
        attributes: Arr::new(),
        visibility: Visibility::Private,
        name: b.ident("View"),
        lifetimes: Arr::from_vec(vec![LifetimeParameter::new(declared)]),
        generics: Arr::new(),
        view: true,
        fields: Arr::from_vec(vec![field]),
        holds: Arr::new(),
        invariants: Arr::new(),
    };
    let stmt = b.stmt(StatementKind::Struct(declaration));

    assert_eq!(
        b.print(vec![stmt]),
        "struct View&['a](\n    data [&'a]u8,\n)"
    );
}

#[test]
fn a_doc_attribute_is_a_doc_attribute_with_one_string_argument() {
    let doc = Attribute::doc(SharedStr::new("hello"), DocKind::Inner, Span::new_error());
    assert!(doc.is_doc());
    assert_eq!(doc.doc_text(), Some("hello"));
    assert!(!doc.kind.is_node());

    let inner = Attribute::doc(SharedStr::new("top"), DocKind::Node, Span::new_error());
    assert!(inner.kind.is_node());
    assert_eq!(inner.doc_text(), Some("top"));

    let mut b = Builder::new();
    let other = plain_attribute(&mut b, "inline", None);
    assert!(!other.is_doc());
    assert_eq!(other.doc_text(), None);

    // `#[doc]` without an argument is not a usable doc
    let bare = plain_attribute(&mut b, "doc", None);
    assert!(bare.is_doc());
    assert_eq!(bare.doc_text(), None);
}

#[test]
fn the_question_mark_attribute_has_no_arguments() {
    let mut b = Builder::new();
    let attribute = plain_attribute(&mut b, "?", None);
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);
    b.edit_signature(stmt, |_, signature| {
        signature.attributes = Arr::from_vec(vec![attribute])
    });

    assert_eq!(b.print(vec![stmt]), "#[?]\nadd() none {}");
}

// ---------- gaps found by the syntax audit ----------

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
fn a_declare_with_only_the_public_flag_still_prints_pub() {
    let mut b = Builder::new();
    let ident = b.ident("x");
    let value = b.uint(1);
    let declare = Declare::new(DeclareKind::Variable(ident), value).apply_ispublic(true);
    let statement = b.stmt(StatementKind::Declare(declare));

    assert_eq!(b.print(vec![statement]), "pub x := 1");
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

#[test]
fn a_function_prints_its_visibility() {
    let cases = [
        (Visibility::Private, "main() none {}"),
        (Visibility::Pub, "pub main() none {}"),
        (Visibility::PubCrate, "pub(crate) main() none {}"),
        (Visibility::PubThis, "pub(this) main() none {}"),
    ];

    for (visibility, expected) in cases {
        let mut b = Builder::new();
        let stmt = function_with_visibility(
            &mut b,
            FunctionKind::Normal,
            vec![],
            None,
            vec![],
            visibility,
        );
        let printed = b.print(vec![stmt]).replace("add", "main");
        assert_eq!(printed, expected);
    }
}

#[test]
fn a_public_method_and_cast_print_pub_in_front() {
    let mut b = Builder::new();
    let ty = b.internal(InternalType::I32);
    let method = function_with_visibility(
        &mut b,
        FunctionKind::Method {
            ty,
            this: ThisType::HAS_THIS.to_parameter_this(None),
        },
        vec![],
        None,
        vec![],
        Visibility::Pub,
    );
    let ty = b.internal(InternalType::I32);
    let cast = function_with_visibility(
        &mut b,
        FunctionKind::Cast { ty },
        vec![(false, "a", InternalType::U8)],
        None,
        vec![],
        Visibility::PubCrate,
    );

    let printed = b.print(vec![method, cast]);
    assert!(
        printed.starts_with("pub i32::add(this) none {}"),
        "{printed}"
    );
    assert!(printed.contains("\npub(crate) i32.(a u8)"), "{printed}");
}

// ---------- heads, attribute arguments, enum spacing ----------

impl Builder {
    /// `Point{x: 1}`
    fn point(&mut self) -> ExpressionId {
        let name = self.ident("Point");
        let field = self.ident("x");
        let value = self.uint(1);
        self.expr(ExpressionKind::Struct(crate::StructLiteral {
            name,
            generics: Arr::new(),
            fields: Arr::from_vec(vec![crate::FieldValue {
                name: field,
                value: Some(value),
            }]),
            rest: false,
        }))
    }

    fn if_with(&mut self, condition: ExpressionId) -> StatementId {
        let then = self.body(vec![]);
        let node = self.expr(ExpressionKind::If(If {
            condition,
            then,
            branch: None,
        }));
        self.expr_stmt(node, false)
    }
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

fn tokens_of(
    b: &mut Builder,
    kinds: Vec<tokenizer::token::TokenKind>,
) -> Arr<tokenizer::token::Token> {
    let tokens = kinds
        .into_iter()
        .map(|kind| tokenizer::token::Token::new(kind, Span::new_error()))
        .collect();
    let _ = b;
    Arr::from_vec(tokens)
}

#[test]
fn attribute_arguments_print_without_a_space_before_a_comma() {
    use tokenizer::token::{TokenKind, symbol::Symbol};

    let mut b = Builder::new();
    let debug = TokenKind::Ident(b.ident("Debug"));
    let clone = TokenKind::Ident(b.ident("Clone"));
    let inner = TokenKind::Ident(b.ident("debug"));
    let name = TokenKind::Ident(b.ident("if"));

    let mut list = Attribute::new(SharedStr::new("derive"), Span::new_error());
    list.arguments = Some(tokens_of(
        &mut b,
        vec![debug, TokenKind::Symbol(Symbol::Comma), clone],
    ));

    let mut nested = Attribute::new(SharedStr::new("when"), Span::new_error());
    nested.arguments = Some(tokens_of(
        &mut b,
        vec![
            name,
            TokenKind::Symbol(Symbol::RoundOpen),
            inner,
            TokenKind::Symbol(Symbol::RoundClose),
        ],
    ));

    let mut buffer = Visualizer::new(&b.krate);
    list.visualize(&mut buffer);
    buffer.newline();
    nested.visualize(&mut buffer);
    assert_eq!(
        buffer.finish(),
        "#[derive(Debug, Clone)]\n#[when(if(debug))]"
    );
}

#[test]
fn an_enum_with_a_representation_keeps_the_space_before_the_variants() {
    let mut b = Builder::new();
    let representation = b.internal(InternalType::U8);
    let with = crate::EnumDeclaration {
        semantics: crate::Semantics::Value,
        attributes: Arr::new(),
        visibility: Visibility::Private,
        name: b.ident("Color"),
        lifetimes: Arr::new(),
        generics: Arr::new(),
        view: false,
        representation: Some(representation),
        variants: Arr::new(),
        holds: Arr::new(),
        invariants: Arr::new(),
    };
    let without = crate::EnumDeclaration {
        semantics: crate::Semantics::Value,
        attributes: Arr::new(),
        visibility: Visibility::Private,
        name: b.ident("Mode"),
        lifetimes: Arr::new(),
        generics: Arr::new(),
        view: false,
        representation: None,
        variants: Arr::new(),
        holds: Arr::new(),
        invariants: Arr::new(),
    };
    let with = b.stmt(StatementKind::Enum(with));
    let without = b.stmt(StatementKind::Enum(without));

    assert_eq!(
        b.print(vec![with, without]),
        "enum Color as u8 ()\nenum Mode()"
    );
}
