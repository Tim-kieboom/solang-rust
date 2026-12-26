//! Types, methods and impls declared inside a body (GRAMMAR 4.5), lowered, typed and run.

use faults::Faultable;
use interpreter::{RunError, Value};
use lowering::LowerFaultTag;

use super::interpreter::{returns, run_f};
use super::lower::lowered;
use super::typeck_items::{compiled, compiled_for, typed_bodies};
use crate::{CompileFault, Target};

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

#[test]
fn an_alias_of_a_body_names_a_type_of_the_body() {
    returns(
        "f() int {\n    struct S(x int)\n    type Many := S\n    get(m &Many) int => m.x\n    get(&S(x: 3))\n}",
        Value::Int(3),
    );
}

const UTIL: (&str, &str) = (
    "<crate>/src/util/util.sol",
    "pub double(x int) int => x * 2\npub same(x int) int => x\npub struct Pair(pub a int, pub b int)\npub trait Twice { twice(&this) int }\nint::impl Twice { twice(&this) int => *this * 2 }\n",
);

/// What `f` of `main`, beside the package `util`, returns.
fn run_with_util(main: &str) -> Result<Value, RunError> {
    let files = [("<crate>/src/lib.sol", main), UTIL];
    let (compiler, krate) = compiled_for(Target::default(), &files);
    let messages: Vec<_> = compiler.faults().iter().map(|it| it.message()).collect();
    assert!(messages.is_empty(), "{messages:?}\n{main}");
    run_f(&compiler, krate, Target::default())
}

#[track_caller]
fn faults_with_util(main: &str) -> Vec<LowerFaultTag> {
    let files = [("<crate>/src/lib.sol", main), UTIL];
    let (compiler, _) = compiled_for(Target::default(), &files);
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
fn an_import_of_a_body_binds_its_names_in_the_block() {
    for main in [
        "f() int {\n    import crate.util.{double}\n    double(21)\n}",
        "f() int {\n    a := double(21)\n    import crate.util.{double}\n    a\n}",
        "f() int {\n    import crate.util\n    util.double(21)\n}",
        "f() int {\n    import crate.util.*\n    p := Pair(a: 40, b: 2)\n    p.a + p.b\n}",
        "f() int {\n    import crate.util.{double as two}\n    g() int => two(21)\n    g()\n}",
        "f() int {\n    import crate.util.{Pair}\n    struct S(p Pair)::{ sum(&this) int => this.p.a + this.p.b }\n    S(p: Pair(a: 40, b: 2)).sum()\n}",
        "f() int {\n    import crate.util.{Twice}\n    n := 21\n    n.twice()\n}",
    ] {
        assert_eq!(run_with_util(main), Ok(Value::Int(42)), "{main}");
    }
}

#[test]
fn an_import_of_a_body_binds_nothing_outside_it() {
    assert_eq!(
        faults_with_util(
            "f() {\n    {\n        import crate.util.{double}\n    }\n    double(1)\n}"
        ),
        [LowerFaultTag::UnknownName]
    );
    assert_eq!(
        faults_with_util("f() {\n    import crate.util.{double}\n}\ng() { double(1) }"),
        [LowerFaultTag::UnknownName]
    );
}

#[test]
fn an_import_of_a_body_that_names_nothing_is_a_fault() {
    assert_eq!(
        faults_with_util("f() {\n    import crate.util.{missing}\n}"),
        [LowerFaultTag::Resolve]
    );
}

#[test]
fn an_import_of_a_body_shares_no_name_with_the_package_or_its_scope() {
    for main in [
        "g() {}\nf() {\n    import crate.util.{double as g}\n}",
        "f() {\n    import crate.util.{double}\n    double := 1\n}",
    ] {
        assert_eq!(
            faults_with_util(main),
            [LowerFaultTag::ShadowedName],
            "{main}"
        );
    }
}

#[test]
fn a_trait_of_a_body_import_is_in_scope_only_there() {
    let files = [
        (
            "<crate>/src/lib.sol",
            "f() {\n    {\n        import crate.util.{Twice}\n    }\n    n := 1\n    n.twice()\n}",
        ),
        UTIL,
    ];
    let (compiler, _) = compiled_for(Target::default(), &files);

    assert!(
        compiler
            .faults()
            .iter()
            .any(|fault| matches!(fault, CompileFault::Type(_))),
    );
}

#[test]
fn what_an_inner_block_imports_or_declares_hides_the_outer_one() {
    for main in [
        "f() int {\n    import crate.util.{double as g}\n    {\n        import crate.util.{same as g}\n        g(42)\n    }\n}",
        "f() int {\n    import crate.util.{Pair}\n    {\n        struct Pair(x int)\n        Pair(x: 42).x\n    }\n}",
        "f() int {\n    struct Pair(x int)\n    {\n        import crate.util.{Pair}\n        p := Pair(a: 40, b: 2)\n        p.a + p.b\n    }\n}",
    ] {
        assert_eq!(run_with_util(main), Ok(Value::Int(42)), "{main}");
    }
}

#[test]
fn a_name_imported_in_a_body_is_taken_in_its_scope() {
    for main in [
        "f() {\n    import crate.util.{double as g}\n    import crate.util.{same as g}\n}",
        "f() {\n    import crate.util.{Pair}\n    struct Pair(x int)\n}",
        "import crate.util.{double}\nf() {\n    import crate.util.{same as double}\n}",
    ] {
        assert_eq!(
            faults_with_util(main),
            [LowerFaultTag::ShadowedName],
            "{main}"
        );
    }
}
