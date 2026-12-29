use ast::{BinaryOperatorKind, Mutable, RangeKind};
use utils::collections::array::Arr;
use vocab::{InternalType, Literal};

use crate::{
    Arm, Block, BodyBuilder, BodyId, BodyKind, Capture, CaptureMode, CaptureSource, Closure,
    ClosureKind, DesugarKind, ExpressionId, ExpressionKind, Hir, Origin, Path, PatternKind,
    Resolution, Statement, StatementKind, Type, TypeKind,
    tests::{Owners, ident, owners, span},
    visualize::{body_to_code, hir_to_code},
};

/// A body under construction, with the pieces most tests need.
struct Sketch {
    owners: Owners,
    builder: BodyBuilder,
}

impl Sketch {
    fn new() -> Self {
        let owners = owners();
        let builder = BodyBuilder::new(BodyId::new(owners.first, 0), BodyKind::Function, span());
        Self { owners, builder }
    }

    fn int(&mut self, value: i64) -> ExpressionId {
        self.builder
            .expression(ExpressionKind::Literal(Literal::Int(value)), span())
    }

    fn local(&mut self, name: &str) -> ExpressionId {
        let local = self.builder.local(ident(name), Mutable::Immut);
        self.read(local)
    }

    fn read(&mut self, local: crate::LocalId) -> ExpressionId {
        let path = Path::new(Resolution::Local(local), span());
        self.builder.expression(ExpressionKind::Path(path), span())
    }

    fn binary(
        &mut self,
        operator: BinaryOperatorKind,
        left: ExpressionId,
        right: ExpressionId,
    ) -> ExpressionId {
        let kind = ExpressionKind::Binary {
            operator,
            left,
            right,
        };
        self.builder.expression(kind, span())
    }

    /// Prints the body with `value` as its value.
    fn print(self, value: ExpressionId) -> String {
        let body = self.builder.finish(value);
        let id = body.id();
        let mut hir = Hir::new(self.owners.krate);
        hir.insert_body(body);
        body_to_code(&hir, &self.owners.map, id)
    }
}

fn block(statements: Vec<Statement>, tail: Option<ExpressionId>) -> ExpressionKind {
    ExpressionKind::Block(Block {
        label: None,
        statements: Arr::from_vec(statements),
        tail,
    })
}

#[test]
fn parameters_come_first_and_operands_show_their_grouping() {
    let mut sketch = Sketch::new();
    let a = sketch.builder.param(ident("a"), Mutable::Immut);
    let b = sketch.builder.param(ident("b"), Mutable::Immut);
    let (a, b) = (sketch.read(a), sketch.read(b));
    let two = sketch.int(2);
    let product = sketch.binary(BinaryOperatorKind::Mul, b, two);
    let sum = sketch.binary(BinaryOperatorKind::Add, a, product);

    assert_eq!(sketch.print(sum), "(a, b) => a + (b * 2)");
}

#[test]
fn a_block_prints_its_statements_then_its_tail() {
    let mut sketch = Sketch::new();
    let total = sketch.builder.local(ident("total"), Mutable::Mut);
    let pattern = sketch.builder.pattern(
        PatternKind::Binding {
            local: total,
            mutable: Mutable::Mut,
            sub: None,
        },
        span(),
    );
    let initializer = sketch.int(1);
    let read = sketch.read(total);
    let statement = Statement::new(
        StatementKind::Let {
            pattern,
            r#type: Some(Type::new(
                TypeKind::Path(Path::new(Resolution::Primitive(InternalType::Int), span())),
                span(),
            )),
            initializer,
        },
        span(),
    );
    let value = sketch
        .builder
        .expression(block(vec![statement], Some(read)), span());

    assert_eq!(
        sketch.print(value),
        "{\n    mut total int := 1\n    total\n}"
    );
}

#[test]
fn a_desugared_loop_says_which_sugar_made_it() {
    let mut sketch = Sketch::new();
    let unit = sketch.builder.expression(ExpressionKind::Unit, span());
    let body = sketch.builder.expression(block(vec![], None), span());
    let looped = sketch.builder.desugared(
        ExpressionKind::Loop {
            label: None,
            body,
            otherwise: None,
        },
        span(),
        Origin::desugar(DesugarKind::ForLoop, span()),
    );
    let statement = Statement::new(StatementKind::Expression(looped), span());
    let value = sketch
        .builder
        .expression(block(vec![statement], Some(unit)), span());

    let printed = sketch.print(value);
    let loop_line = printed.lines().nth(1).expect("the loop line");
    assert!(loop_line.starts_with("    for {}"), "{printed}");
    assert!(loop_line.ends_with("// desugared: for loop"), "{printed}");
    assert!(!printed.lines().nth(2).expect("the tail").contains("//"));
}

#[test]
fn match_arms_print_patterns_guards_and_inferred_variants() {
    let mut sketch = Sketch::new();
    let subject = sketch.local("found");
    let payload = sketch.builder.local(ident("x"), Mutable::Immut);
    let binding = sketch.builder.pattern(
        PatternKind::Binding {
            local: payload,
            mutable: Mutable::Immut,
            sub: None,
        },
        span(),
    );
    let mut path = Path::new(
        Resolution::Language(crate::LanguageItem::OptionSome),
        span(),
    );
    path.tail = Arr::new();
    let some = sketch.builder.pattern(
        PatternKind::Path {
            path,
            inferred: false,
            fields: Some(crate::PatternFields {
                fields: Arr::from_array([crate::PatternField {
                    name: None,
                    pattern: binding,
                }]),
                rest: ast::RestMarker::Absent,
            }),
        },
        span(),
    );
    let wild = sketch.builder.pattern(PatternKind::Wild, span());
    let guard = {
        let zero = sketch.int(0);
        let read = sketch.read(payload);
        sketch.binary(BinaryOperatorKind::Greater, read, zero)
    };
    let (taken, other) = (sketch.int(1), sketch.int(2));
    let value = sketch.builder.expression(
        ExpressionKind::Match {
            scrutinee: subject,
            arms: Arr::from_array([
                Arm {
                    pattern: some,
                    guard: Some(guard),
                    body: taken,
                    span: span(),
                },
                Arm {
                    pattern: wild,
                    guard: None,
                    body: other,
                    span: span(),
                },
            ]),
        },
        span(),
    );

    assert_eq!(
        sketch.print(value),
        "match found {\n    Option.Some(x) if x > 0 => 1,\n    _ => 2,\n}"
    );
}

#[test]
fn a_closure_names_what_it_captures_as_the_enclosing_body_does() {
    let mut sketch = Sketch::new();
    let base = sketch.builder.local(ident("base"), Mutable::Immut);

    let mut inner = BodyBuilder::new(
        BodyId::new(sketch.owners.first, 1),
        BodyKind::Closure,
        span(),
    );
    let item = inner.param(ident("item"), Mutable::Immut);
    let item_read = inner.expression(
        ExpressionKind::Path(Path::new(Resolution::Local(item), span())),
        span(),
    );
    let captured = inner.expression(
        ExpressionKind::Path(Path::new(Resolution::Capture(0), span())),
        span(),
    );
    let sum = inner.expression(
        ExpressionKind::Binary {
            operator: BinaryOperatorKind::Add,
            left: item_read,
            right: captured,
        },
        span(),
    );
    let inner = inner.finish(sum);
    let closure = Closure {
        kind: ClosureKind::Closure,
        asyncness: ast::Asyncness::Sync,
        captures: Arr::from_array([Capture {
            source: CaptureSource::Local(base),
            mode: CaptureMode::Move,
        }]),
        parameters: Arr::from_slice(inner.parameters()),
        parameter_types: Arr::new(),
        body: inner.id(),
    };
    let value = sketch
        .builder
        .expression(ExpressionKind::Closure(closure), span());

    let outer = sketch.builder.finish(value);
    let id = outer.id();
    let mut hir = Hir::new(sketch.owners.krate);
    hir.insert_body(inner);
    hir.insert_body(outer);

    assert_eq!(
        body_to_code(&hir, &sketch.owners.map, id),
        "move Fn{ item => item + base }"
    );
}

#[test]
fn types_print_in_sol_syntax() {
    let sketch = Sketch::new();
    let int = || {
        Type::new(
            TypeKind::Path(Path::new(Resolution::Primitive(InternalType::Int), span())),
            span(),
        )
    };
    let hir = Hir::new(sketch.owners.krate);
    let mut printer = crate::visualize::Visualizer::new(&hir, &sketch.owners.map);

    printer.ty(&Type::new(TypeKind::Optional(Box::new(int())), span()));
    printer.write(" ");
    printer.ty(&Type::new(
        TypeKind::Ref {
            lifetime: None,
            mutable: Mutable::Mut,
            inner: Box::new(int()),
        },
        span(),
    ));
    printer.write(" ");
    printer.ty(&Type::new(
        TypeKind::Array {
            length: None,
            kind: ast::ArrayKind::Dynamic,
            lifetime: None,
            element: Box::new(int()),
        },
        span(),
    ));
    printer.write(" ");
    printer.ty(&Type::new(
        TypeKind::Tuple(Arr::from_array([int(), int()])),
        span(),
    ));

    assert_eq!(printer.finish(), "?int &mut int [dyn]int (int, int)");
}

#[test]
fn an_inclusive_range_prints_its_symbol() {
    let mut sketch = Sketch::new();
    let (start, end) = (sketch.int(1), sketch.int(10));
    let range = sketch.builder.expression(
        ExpressionKind::Range {
            start: Some(start),
            end: Some(end),
            kind: RangeKind::Inclusive,
        },
        span(),
    );

    assert_eq!(sketch.print(range), "1..=10");
}

#[test]
fn the_crate_printout_lists_items_in_definition_order() {
    let owners = owners();
    let mut hir = Hir::new(owners.krate);
    for (def, name) in [(owners.second, "second"), (owners.first, "first")] {
        let mut builder = BodyBuilder::new(BodyId::new(def, 0), BodyKind::Function, span());
        let a = builder.param(ident("a"), Mutable::Immut);
        let read = builder.expression(
            ExpressionKind::Path(Path::new(Resolution::Local(a), span())),
            span(),
        );
        let body = builder.finish(read);
        hir.insert_item(crate::Item {
            def,
            span: span(),
            attributes: Arr::new(),
            visibility: ast::Visibility::Private,
            kind: crate::ItemKind::Function(Box::new(crate::Function {
                foreign: None,
                name: ident(name),
                kind: crate::FunctionKind::Normal,
                asyncness: ast::Asyncness::Sync,
                safety: ast::Safety::Safe,
                constness: ast::Constness::Runtime,
                generics: crate::Generics::none(),
                parameters: Arr::from_array([crate::Parameter {
                    attributes: Arr::new(),
                    name: ident("a"),
                    mutable: Mutable::Immut,
                    r#type: Type::new(
                        TypeKind::Path(Path::new(Resolution::Primitive(InternalType::Int), span())),
                        span(),
                    ),
                    default: None,
                }]),
                return_type: Type::new(
                    TypeKind::Path(Path::new(Resolution::Primitive(InternalType::Int), span())),
                    span(),
                ),
                this_bounds: Arr::new(),
                constant: false,
                contracts: Arr::new(),
                body: Some(body.id()),
            })),
        });
        hir.insert_body(body);
    }

    assert_eq!(
        hir_to_code(&hir, &owners.map),
        "first(a int) int => a\nsecond(a int) int => a\n"
    );
}
