//! The MIR printer, on bodies built by hand: nothing lowers to MIR yet.

use ast::{BinaryOperatorKind, Mutable, UnaryOperatorKind};
use collect::DefId;
use mir::{
    AssertKind, Body, Constant, ConstantKind, Local, Mir, Operand, Place, Projection, Rvalue,
    Statement, StatementKind, SwitchCase, Terminator, TerminatorKind, Unwind,
};
use thir::{Item, Thir, Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::{Ident, InternalType, Literal};

use crate::{Compiler, tests::typeck_items::compiled};

const SOURCE: &str = "struct Point(x int, y int)\nadd(a int, b int) int => a + b";

/// The function `add` and the struct `Point`, and the names of their parameters and fields.
fn declarations(thir: &Thir) -> (DefId, DefId, Vec<Ident>, Vec<Ident>) {
    let (mut add, mut point) = (None, None);
    for (def, item) in thir.items() {
        match item {
            Item::Function(signature) => {
                let names = signature.parameters.iter().map(|it| it.name.clone());
                add = Some((def, names.collect()));
            }
            Item::Struct(declaration) => {
                let names = declaration.fields.iter().map(|it| it.name.clone());
                point = Some((def, names.collect()));
            }
            _ => {}
        }
    }
    let (add, parameters) = add.expect("add");
    let (point, fields) = point.expect("Point");
    (add, point, parameters, fields)
}

fn printed(build: impl FnOnce(&mut Thir, DefId, DefId, &[Ident], &[Ident]) -> Body) -> String {
    let (compiler, krate): (Compiler, _) = compiled(SOURCE);
    let data = compiler.crate_data(krate).expect("compiled");
    let mut thir = data.thir().clone();
    let (add, point, parameters, fields) = declarations(&thir);
    let body = build(&mut thir, add, point, &parameters, &fields);
    let mut mir = Mir::new(krate, thir.types().clone());
    mir.insert_body(add, body);
    mir::visualize::mir_to_code(&mir, compiler.crates())
}

fn primitive(thir: &mut Thir, primitive: InternalType) -> TypeId {
    thir.intern(Type::Primitive(primitive))
}

fn local(name: Option<&Ident>, r#type: TypeId) -> Local {
    Local {
        name: name.cloned(),
        mutable: Mutable::Immut,
        r#type,
        span: Span::new_error(),
    }
}

fn copy(local: mir::LocalId) -> Operand {
    Operand::Copy(Place::local(local))
}

fn assign(place: Place, value: Rvalue) -> Statement {
    Statement {
        kind: StatementKind::Assign { place, value },
        span: Span::new_error(),
        written: Span::new_error(),
    }
}

fn end(body: &mut Body, block: mir::BlockId, kind: TerminatorKind) {
    body.block_mut(block).terminator = Some(Terminator {
        kind,
        span: Span::new_error(),
    });
}

#[test]
fn locals_blocks_and_an_overflow_check() {
    let text = printed(|thir, _, _, names, _| {
        let int = primitive(thir, InternalType::Int);
        let bool = primitive(thir, InternalType::Bool);
        let mut body = Body::new(int, Span::new_error());
        let a = body.alloc_parameter(local(Some(&names[0]), int));
        let b = body.alloc_parameter(local(Some(&names[1]), int));
        let overflows = body.alloc_local(local(None, bool));
        let entry = body.alloc_block();
        let next = body.alloc_block();

        body.block_mut(entry).statements.push(assign(
            Place::local(overflows),
            Rvalue::Overflows {
                operator: BinaryOperatorKind::Add,
                left: copy(a),
                right: copy(b),
            },
        ));
        end(
            &mut body,
            entry,
            TerminatorKind::Assert {
                condition: copy(overflows),
                expected: false,
                kind: AssertKind::Overflow,
                target: next,
                unwind: Unwind::Continue,
            },
        );
        let result = body.return_local();
        body.block_mut(next).statements.push(assign(
            Place::local(result),
            Rvalue::Binary {
                operator: BinaryOperatorKind::Add,
                left: copy(a),
                right: copy(b),
            },
        ));
        end(&mut body, next, TerminatorKind::Return);
        body
    });

    assert_eq!(
        text,
        "add() {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    _3 bool
    'bb0: {
        _3 = overflows(_1 + _2)
        assert(!_3, Overflow) -> bb1
    }
    'bb1: {
        _0 = _1 + _2
        return
    }
}
"
    );
}

#[test]
fn every_value_and_terminator() {
    let text = printed(|thir, add, point, _, fields| {
        let int = primitive(thir, InternalType::Int);
        let none = primitive(thir, InternalType::None);
        let mut body = Body::new(none, Span::new_error());
        let value = body.alloc_local(Local {
            name: None,
            mutable: Mutable::Mut,
            r#type: int,
            span: Span::new_error(),
        });
        let blocks: Vec<_> = (0..6).map(|_| body.alloc_block()).collect();

        let one = Operand::Constant(Constant {
            kind: ConstantKind::Literal(Literal::Int(1)),
            r#type: int,
        });
        let unit = Operand::Constant(Constant {
            kind: ConstantKind::Unit,
            r#type: none,
        });
        let field = Place {
            local: value,
            projections: vec![
                Projection::Dereference,
                Projection::Field {
                    index: 0,
                    name: fields[0].clone(),
                    owner: mir::Owner::Plain,
                },
            ],
        };
        let statements = [
            assign(Place::local(value), Rvalue::Use(one.clone())),
            assign(
                Place::local(value),
                Rvalue::Unary {
                    operator: UnaryOperatorKind::Negative,
                    operand: copy(value),
                },
            ),
            assign(Place::local(value), Rvalue::NegationOverflows(copy(value))),
            assign(
                Place::local(value),
                Rvalue::Reference {
                    mutable: Mutable::Mut,
                    place: field.clone(),
                },
            ),
            assign(
                Place::local(value),
                Rvalue::Aggregate {
                    r#struct: point,
                    fields: Arr::from_array([one.clone(), unit]),
                },
            ),
            assign(field, Rvalue::Use(copy(value))),
        ];
        body.block_mut(blocks[0]).statements.extend(statements);

        end(&mut body, blocks[0], TerminatorKind::Goto(blocks[1]));
        end(
            &mut body,
            blocks[1],
            TerminatorKind::Switch {
                value: copy(value),
                r#type: int,
                cases: Arr::from_array([SwitchCase {
                    value: Literal::Int(1),
                    target: blocks[2],
                }]),
                otherwise: blocks[3],
            },
        );
        let destination = Place::local(value);
        end(
            &mut body,
            blocks[2],
            TerminatorKind::Call {
                function: mir::FunctionRef::plain(add),
                arguments: Arr::from_array([copy(value), one.clone()]),
                destination: destination.clone(),
                target: Some(blocks[3]),
                unwind: Unwind::Cleanup(blocks[4]),
            },
        );
        end(
            &mut body,
            blocks[3],
            TerminatorKind::Call {
                function: mir::FunctionRef::plain(add),
                arguments: Arr::from_array([]),
                destination,
                target: None,
                unwind: Unwind::Continue,
            },
        );
        end(
            &mut body,
            blocks[4],
            TerminatorKind::Drop {
                place: Place::local(value),
                r#type: int,
                moved: Box::default(),
                target: blocks[5],
                unwind: Unwind::Continue,
            },
        );
        end(&mut body, blocks[5], TerminatorKind::Resume);
        let last = body.alloc_block();
        end(&mut body, last, TerminatorKind::Unreachable);
        body
    });

    assert_eq!(
        text,
        "add() {
    _0 none
    mut _1 int
    'bb0: {
        _1 = 1int
        _1 = -_1
        _1 = overflows(-_1)
        _1 = &mut (*_1).x
        _1 = Point(1int, ())
        (*_1).x = _1
        goto bb1
    }
    'bb1: {
        switch _1 { 1int => bb2, _ => bb3 }
    }
    'bb2: {
        _1 = add(_1, 1int) -> bb3, unwind bb4
    }
    'bb3: {
        _1 = add()
    }
    'bb4: {
        drop(_1) -> bb5
    }
    'bb5: {
        resume
    }
    'bb6: {
        unreachable
    }
}
"
    );
}
