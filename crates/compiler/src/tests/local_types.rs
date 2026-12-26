//! Types, methods and impls declared inside a body (GRAMMAR 4.5), lowered, typed and run.

use faults::Faultable;
use interpreter::Value;
use lowering::LowerFaultTag;

use super::interpreter::returns;
use super::lower::lowered;
use super::typeck_items::{compiled, typed_bodies};
use crate::CompileFault;

fn lower_faults(source: &str) -> Vec<LowerFaultTag> {
    let (compiler, _) = compiled(source);
    compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Lower(fault) => Some(fault.kind().tag()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_struct_of_a_body_is_made_and_read() {
    returns(
        "f() int {\n    struct Pair(a int, b int = 2)\n    p := Pair(a: 40, ..)\n    p.a + p.b\n}",
        Value::Int(42),
    );
}

#[test]
fn a_type_of_a_body_is_visible_above_its_declaration_and_to_the_items_of_the_block() {
    returns(
        "f() int {\n    make(x int) Point => Point(x: x)\n    struct Line(from Point, to Point)\n    line := Line(from: make(1), to: make(5))\n    struct Point(x int)\n    line.to.x - line.from.x\n}",
        Value::Int(4),
    );
}

#[test]
fn a_struct_of_a_body_has_methods() {
    returns(
        "f() int {\n    struct Count(n int)::{\n        add(&mut this, by int) { this.n += by }\n        get(&this) int => this.n\n        start() Count => Count(n: 1)\n    }\n    mut c := Count.start()\n    c.add(41)\n    c.get()\n}",
        Value::Int(42),
    );
}

#[test]
fn a_method_block_of_a_body_stands_apart_from_its_type() {
    returns(
        "f() int {\n    struct Count(n int)\n    Count::{ twice(&this) int => this.n * 2 }\n    Count(n: 4).twice()\n}",
        Value::Int(8),
    );
}

#[test]
fn an_enum_of_a_body_is_made_and_matched() {
    returns(
        "f() int {\n    enum Shape (Dot, Square(int))\n    area(s Shape) int => match s {\n        Shape.Dot => 0\n        Shape.Square(side) => side * side\n    }\n    area(Shape.Square(3)) + area(Shape.Dot)\n}",
        Value::Int(9),
    );
}

#[test]
fn a_type_declaration_of_a_body_names_a_type() {
    returns(
        "f() int {\n    type Number := int\n    type Id := distinct int\n    take(id Id) int => 1\n    n Number := 4\n    n\n}",
        Value::Int(4),
    );
}

#[test]
fn a_type_of_a_body_is_generic_on_its_own() {
    returns(
        "f() int {\n    struct Both<T>(a T, b T)\n    p := Both(a: 1, b: 2)\n    q := Both(a: true, b: false)\n    if q.a { p.a + p.b } else { 0 }\n}",
        Value::Int(3),
    );
}

#[test]
fn a_type_of_a_body_implements_a_trait() {
    returns(
        "trait Area { area(&this) int }\nof<T: Area>(x &T) int => x.area()\nf() int {\n    struct Square(side int)\n    Square::impl Area { area(&this) int => this.side * this.side }\n    s := Square(side: 5)\n    of(&s)\n}",
        Value::Int(25),
    );
}

#[test]
fn a_value_of_a_type_of_a_body_leaves_it_through_a_trait_object() {
    returns(
        "trait Named { id(&this) int }\nwith(n &dyn Named) int => n.id()\nf() int {\n    struct S(x int)\n    S::impl Named { id(&this) int => this.x }\n    s := S(x: 7)\n    with(&s)\n}",
        Value::Int(7),
    );
}

#[test]
fn two_blocks_declare_types_of_one_name() {
    returns(
        "f() int {\n    a := {\n        struct S(x int)\n        S(x: 1).x\n    }\n    b := {\n        struct S(y int)\n        S(y: 2).y\n    }\n    a * 10 + b\n}",
        Value::Int(12),
    );
}

#[test]
fn a_type_of_a_body_is_not_named_outside_it() {
    assert_eq!(
        lower_faults("f() {\n    {\n        struct S(x int)\n    }\n    s := S(x: 1)\n}"),
        [LowerFaultTag::UnknownName]
    );
    assert_eq!(
        lower_faults("f() { struct S(x int) }\ng(s S) {}"),
        [LowerFaultTag::UnknownName]
    );
}

#[test]
fn a_type_of_a_body_sees_nothing_of_the_function_around_it() {
    // GRAMMAR 4.5: no type parameters, no locals
    assert_eq!(
        lower_faults("f<T>(x T) { struct Pair(a T) }"),
        [LowerFaultTag::UnknownName]
    );
    assert_eq!(
        lower_faults("f() {\n    n := 1\n    struct S(x int)::{ get(&this) int => n }\n}"),
        [LowerFaultTag::LocalFromOuterFunction]
    );
}

#[test]
fn an_item_of_a_body_hides_nothing_of_the_package_or_of_its_scope() {
    for source in [
        "struct Point(x int)\nf() { struct Point(x int) }",
        "g() {}\nf() { struct g(x int) }",
        "f() {\n    struct S(x int)\n    struct S(y int)\n}",
        "f() {\n    struct S(x int)\n    S := 1\n}",
    ] {
        assert_eq!(
            lower_faults(source),
            [LowerFaultTag::ShadowedName],
            "{source}"
        );
    }
    // it may hide one of an enclosing block
    assert_eq!(
        lower_faults("f() {\n    struct S(x int)\n    {\n        struct S(y int)\n    }\n}"),
        []
    );
}

#[test]
fn a_method_or_an_impl_in_a_body_is_for_a_type_of_the_same_block() {
    for source in [
        "struct P(x int)\nf() { P::{ get(&this) int => 1 } }",
        "f() { int::{ get(&this) int => 1 } }",
        "trait T {}\nf() { int::impl T {} }",
        "f() {\n    struct S(x int)\n    {\n        S::{ get(&this) int => 1 }\n    }\n}",
    ] {
        assert_eq!(
            lower_faults(source),
            [LowerFaultTag::NonLocalImpl],
            "{source}"
        );
    }
}

#[test]
fn the_body_of_a_method_of_a_local_type_is_typed() {
    assert_eq!(
        typed_bodies("f() {\n    struct S(x int)::{ get(&this) int => true }\n}").1,
        [typeck::TypeFaultTag::MismatchedTypes]
    );
}

#[test]
fn a_type_of_a_body_is_printed_in_it() {
    let (text, tags) = lowered("f() {\n    struct S(x int)\n    s := S(x: 1)\n}");

    assert!(tags.is_empty(), "{tags:?}\n{text}");
    let body = text.find("f() none => {").expect("the function");
    let declared = text.find("struct S(x int)").expect("the struct");
    let used = text.find("s := ").expect("the use");
    assert!(body < declared && declared < used, "{text}");
}
