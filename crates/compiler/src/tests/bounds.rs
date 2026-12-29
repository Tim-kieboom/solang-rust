//! Bounds (GRAMMAR 3.1, 5.18, 5.26): what a type parameter is bounded by says which methods can be called on it,
//! and every type that takes its place has to implement those traits.

use faults::Faultable;
use interpreter::Value;
use typeck::TypeFaultTag;

use super::{interpreter::returns, typeck_items::typed_bodies};
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

/// The tags of every type fault of `source`.
fn faults(source: &str) -> Vec<TypeFaultTag> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiled");
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect()
}

#[track_caller]
fn assert_faults(source: &str, expected: &[TypeFaultTag]) {
    let (text, _) = typed_bodies(source);
    assert_eq!(faults(source), expected, "{source}\n{text}");
}

/// `Square` and `Line` have an area, `Bare` has none.
fn shapes(rest: &str) -> String {
    format!(
        "trait Area {{\n    area(&this) int\n    doubled(&this) int => this.area() * 2\n}}\n\
         struct Square(side int)\nstruct Line(length int)\nstruct Bare(v int)\n\
         Square::impl Area area(&this) int => this.side * this.side\n\
         Line::impl Area {{\n    area(&this) int => 0\n    doubled(&this) int => this.length\n}}\n{rest}"
    )
}

#[test]
fn a_method_of_a_bound_is_called_on_a_parameter() {
    returns(
        &shapes(
            "twice<T: Area>(x T) int => x.area() + x.area()\nf() int => twice(Square(side: 3)) + twice(Line(length: 9))",
        ),
        Value::Int(18),
    );
    returns(
        &shapes("once<T>(x &T) int where T: Area => x.area()\nf() int => once(&Square(side: 3))"),
        Value::Int(9),
    );
}

#[test]
fn an_impl_trait_parameter_is_a_parameter_without_a_name() {
    returns(
        &shapes(
            "of(x impl Area, y &impl Area) int => x.area() + y.area()\nf() int => of(Square(side: 3), &Square(side: 1))",
        ),
        Value::Int(10),
    );
    returns(
        &shapes(
            "pick<T>(first T, x impl Area) T {\n    x.area()\n    first\n}\nf() int => pick<int>(4, Square(side: 2))",
        ),
        Value::Int(4),
    );
}

#[test]
fn a_default_method_calls_the_methods_of_its_trait() {
    returns(
        &shapes("f() int => Square(side: 3).doubled() + Line(length: 1).doubled()"),
        Value::Int(19),
    );
    // the impl's method is the one that runs, also through a parameter
    returns(
        &shapes("g<T: Area>(x T) int => x.doubled()\nf() int => g(Line(length: 7))"),
        Value::Int(7),
    );
}

#[test]
fn a_supertrait_gives_its_methods_too() {
    returns(
        &shapes(
            "trait Solid: Area {\n    volume(&this) int => this.area() * 3\n}\nSquare::impl Solid {}\n\
             g<T: Solid>(x T) int => x.area() + x.volume()\nf() int => g(Square(side: 2))",
        ),
        Value::Int(16),
    );
}

#[test]
fn only_the_methods_of_the_bounds_are_there() {
    assert_faults(
        &shapes("g<T>(x &T) int => x.area()"),
        &[TypeFaultTag::UnknownItem],
    );
    assert_faults(
        &shapes("g<T: Area>(x &T) int => x.volume()"),
        &[TypeFaultTag::UnknownItem],
    );
}

#[test]
fn two_bounds_with_one_method_are_ambiguous() {
    assert_faults(
        &shapes("trait Land {\n    area(&this) int\n}\ng<T: Area + Land>(x &T) int => x.area()"),
        &[TypeFaultTag::AmbiguousMethod],
    );
}

#[test]
fn a_type_without_the_trait_cannot_take_the_place_of_a_bounded_parameter() {
    let bare = |rest: &str| assert_faults(&shapes(rest), &[TypeFaultTag::BoundNotMet]);
    bare("g<T: Area>(x T) {}\nf() { g(Bare(v: 1)) }");
    bare("g(x impl Area) {}\nf() { g(1) }");
    bare("g<T: Area>(x T) {}\nh<U>(x U) { g(x) }");
    bare("trait Solid: Area {}\nBare::impl Solid {}");
}

/// `::where` bounds what the head of the block declares, for every method and impl in it.
fn pair(rest: &str) -> String {
    format!(
        "pub struct Pair<T>(a T, b T)\nPair<T>::where T: PartialEq {{\n    same(&this) bool => this.a == this.b\n    impl PartialEq eq(&this, other &Pair<T>) bool => this.a == other.a && this.b == other.b\n}}\n{rest}"
    )
}

#[test]
fn the_methods_of_a_where_block_use_its_bounds() {
    let source = pair(
        "f() int {\n    p := Pair(a: 1, b: 1)\n    q := Pair(a: 1, b: 2)\n    mut n := 0\n    if p.same() { n += 1 }\n    if q.same() { n += 10 }\n    if p.eq(&p) { n += 100 }\n    if p.eq(&q) { n += 1000 }\n    n\n}",
    );
    returns(&source, Value::Int(101));
}

#[test]
fn a_method_of_a_where_block_needs_its_bounds() {
    let source = "trait Named { id(&this) int }\npub struct Plain(n int)\npub struct Holder<T>(a T)\nHolder<T>::where T: Named {\n    id(&this) int => this.a.id()\n}\nf() int => Holder(a: Plain(n: 1)).id()";
    assert_eq!(faults(source), [TypeFaultTag::BoundNotMet]);
}
