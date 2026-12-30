//! Traits and impls (GRAMMAR 2.3, 4, 5.26), end to end: an impl gives a type the methods of its trait, which are
//! called like its own, and what is wrong with an impl is a fault.

use faults::Faultable;
use interpreter::Value;
use typeck::TypeFaultTag;

use super::{
    interpreter::returns,
    typeck_items::{typed_bodies, typed_crate},
};
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

/// The tags of every fault of `source`, of whichever stage.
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

const POINT: &str = "struct Point(x int, y int)\ntrait Sum {\n    sum(&this) int\n}\n";

fn with_point(rest: &str) -> String {
    format!("{POINT}{rest}")
}

#[test]
fn a_method_of_a_trait_is_called_on_a_type_that_implements_it() {
    returns(
        &with_point(
            "Point::impl Sum {\n    sum(&this) int => this.x + this.y\n}\nf() int => Point(x: 40, y: 2).sum()",
        ),
        Value::Int(42),
    );
}

#[test]
fn the_compact_and_the_block_forms_are_impls_too() {
    returns(
        &with_point("Point::impl Sum sum(&this) int => this.x\nf() int => Point(x: 4, y: 2).sum()"),
        Value::Int(4),
    );
    returns(
        &with_point(
            "Point::{\n    impl Sum sum(&this) int => this.y\n}\nf() int => Point(x: 4, y: 2).sum()",
        ),
        Value::Int(2),
    );
}

#[test]
fn two_types_implement_one_trait() {
    returns(
        &with_point(
            "struct One(v int)\nPoint::impl Sum sum(&this) int => this.x + this.y\nOne::impl Sum sum(&this) int => this.v\nf() int => Point(x: 1, y: 2).sum() + One(v: 39).sum()",
        ),
        Value::Int(42),
    );
}

#[test]
fn a_generic_type_implements_a_trait() {
    returns(
        "struct Wrap<T>(value T)\ntrait Count {\n    count(&this) int\n}\nWrap<T>::impl Count count(&this) int => 1\nf() int => Wrap(value: true).count() + Wrap(value: 'a').count()",
        Value::Int(2),
    );
}

#[test]
fn a_default_method_is_there_unless_the_impl_has_its_own() {
    let shape = "struct A(v int)\nstruct B(v int)\ntrait Named {\n    id(&this) int => 40\n}\n";
    returns(
        &format!(
            "{shape}A::impl Named {{}}\nB::impl Named id(&this) int => 2\nf() int => A(v: 0).id() + B(v: 0).id()"
        ),
        Value::Int(42),
    );
    returns(
        &format!("{shape}A::impl(Named) {{}}\nf() int => A(v: 0).id()"),
        Value::Int(40),
    );
}

#[test]
fn a_method_of_the_type_comes_before_one_of_a_trait() {
    returns(
        &with_point(
            "Point::sum(&this) int => 1\nPoint::impl Sum sum(&this) int => 2\nf() int => Point(x: 0, y: 0).sum()",
        ),
        Value::Int(1),
    );
}

#[test]
fn a_required_method_is_in_every_impl() {
    assert_faults(
        &with_point("Point::impl Sum {}"),
        &[TypeFaultTag::MissingTraitMethod],
    );
    assert_faults(
        &with_point("Point::impl(Sum) {}"),
        &[TypeFaultTag::MissingTraitMethod],
    );
}

#[test]
fn a_type_implements_a_trait_once() {
    assert_faults(
        &with_point("Point::impl Sum sum(&this) int => 1\nPoint::impl Sum sum(&this) int => 2"),
        &[TypeFaultTag::OverlappingImpl],
    );
    assert_faults(
        "struct Wrap<T>(value T)\ntrait Count {}\nWrap<T>::impl Count {}\nWrap<u8>::impl Count {}",
        &[TypeFaultTag::OverlappingImpl],
    );
    assert_faults(
        "struct Wrap<T>(value T)\ntrait Count {}\nWrap<u8>::impl Count {}\nWrap<bool>::impl Count {}",
        &[],
    );
}

#[test]
fn two_traits_with_one_method_name_are_ambiguous() {
    let source = "struct A(v int)\ntrait One {\n    id(&this) int => 1\n}\ntrait Two {\n    id(&this) int => 2\n}\nA::impl One {}\nA::impl Two {}\n";
    assert_faults(source, &[]);
    assert_faults(
        &format!("{source}f() int => A(v: 0).id()"),
        &[TypeFaultTag::AmbiguousMethod],
    );
}

#[test]
fn a_field_and_a_method_may_share_a_name() {
    returns(
        "struct A(v int)\nA::v(&this) int => this.v + 1\nf() int {\n    a := A(v: 1)\n    a.v() * 10 + a.v\n}",
        Value::Int(21),
    );
    returns(
        "struct A(v int)\ntrait V {\n    v(&this) int => 7\n}\nA::impl V {}\nf() int => A(v: 0).v()",
        Value::Int(7),
    );
}

#[test]
fn a_closure_in_a_field_is_called_in_parentheses() {
    returns(
        "struct A<F>(run F)\nf() int {\n    a := A(run: Fn{=> 5})\n    (a.run)()\n}",
        Value::Int(5),
    );
}

#[test]
fn a_call_of_a_field_alone_is_reported() {
    assert_faults(
        "struct A(v int)\nf(a A) int => a.v()",
        &[TypeFaultTag::FieldNotMethod],
    );
}

#[test]
fn an_impl_of_a_trait_and_a_type_of_others_is_an_orphan() {
    assert_faults(
        "int::impl Clone {}",
        &[TypeFaultTag::OrphanMethod, TypeFaultTag::OverlappingImpl],
    );
    // the trait or the type is of this crate
    assert_faults("trait Mine {}\nint::impl Mine {}", &[]);
    assert_faults("struct A()\nA::impl Clone {}", &[]);
}

#[test]
fn a_method_that_is_not_of_the_trait_or_not_as_declared_is_reported() {
    assert_faults(
        &with_point("Point::impl Sum {\n    sum(&this) int => 1\n    other(&this) int => 2\n}"),
        &[TypeFaultTag::UnknownTraitItem],
    );
    assert_faults(
        &with_point("Point::impl Sum sum(&this) bool => true"),
        &[TypeFaultTag::TraitItemMismatch],
    );
    assert_faults(
        "struct A()\ntrait T {}\nA::impl A {}",
        &[TypeFaultTag::NotYetSupported],
    );
}

#[test]
fn a_method_of_a_trait_needs_the_trait_in_scope() {
    let shapes = "pub struct Data(pub v int)\npub trait Read {\n    read(&this) int => 1\n}\nData::impl Read {}\n";
    let check = |import: &str, expected: &[TypeFaultTag]| {
        let main = format!("import crate.shapes.{{{import}}}\nf(d Data) int => d.read()\n");
        let (text, tags) = typed_crate(&[
            (super::root_file(&main), &main),
            ("<crate>/src/shapes/shapes.sol", shapes),
        ]);
        assert_eq!(tags, expected, "{import}\n{text}");
    };

    check("Data, Read", &[]);
    check("Data", &[TypeFaultTag::UnknownItem]);
}
