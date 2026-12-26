//! Associated types (GRAMMAR 4): a trait names a type that each impl gives, written `This.Name` in the trait
//! and its impls, and `T.Name` for a parameter bounded by the trait.

use faults::Faultable;
use interpreter::Value;
use typeck::TypeFaultTag;

use super::{interpreter::returns, typeck_items::typed_bodies};
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

/// The tags of every fault of `source`.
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

/// `Number` gives an `int`, `Flag` a `bool`.
fn getters(rest: &str) -> String {
    format!(
        "trait Get {{\n    type Item\n    get(&this) This.Item\n    again(&this) This.Item => this.get()\n}}\n\
         struct Number(value int)\nstruct Flag(value bool)\n\
         Number::impl Get {{\n    type Item := int\n    get(&this) This.Item => this.value\n}}\n\
         Flag::impl Get {{\n    type Item := bool\n    get(&this) bool => this.value\n}}\n{rest}"
    )
}

#[test]
fn a_method_returns_the_type_its_impl_gives() {
    returns(
        &getters("f() int => Number(value: 4).get() + 1"),
        Value::Int(5),
    );
    returns(
        &getters("f() int => Number(value: 6).again()"),
        Value::Int(6),
    );
}

#[test]
fn a_parameter_has_the_associated_types_of_its_bounds() {
    returns(
        &getters(
            "take<T: Get>(x &T) T.Item => x.get()\n\
             f() int => if take(&Flag(value: true)) { take(&Number(value: 7)) } else { 0 }",
        ),
        Value::Int(7),
    );
    returns(
        &getters(
            "pass<T: Get>(x &T) T.Item {\n    y T.Item := x.again()\n    y\n}\n\
             f() int => pass(&Number(value: 9))",
        ),
        Value::Int(9),
    );
}

#[test]
fn an_associated_type_of_a_generic_impl_can_name_its_parameters() {
    returns(
        &getters(
            "struct Wrap<T>(value T)\n\
             Wrap<T>::impl Get {\n    type Item := &T\n    get(&this) This.Item => &this.value\n}\n\
             f() int => Wrap(value: 3).get() + Wrap(value: Number(value: 0)).get().get()",
        ),
        Value::Int(3),
    );
}

#[test]
fn an_associated_type_of_a_supertrait_is_there_too() {
    returns(
        &getters(
            "trait Keep: Get {\n    keep(&this) This.Item => this.get()\n}\nNumber::impl Keep {}\n\
             f() int => Number(value: 8).keep()",
        ),
        Value::Int(8),
    );
}

#[test]
fn an_associated_type_has_no_default() {
    assert_faults(
        "trait Get {\n    type Item := int\n}",
        &[TypeFaultTag::AssocTypeDefault],
    );
}

#[test]
fn an_impl_gives_each_associated_type_of_its_trait_and_no_other() {
    let head = "trait Get {\n    type Item\n}\nstruct Number(value int)\n";
    assert_faults(
        &format!("{head}Number::impl Get {{}}"),
        &[TypeFaultTag::MissingTraitItem],
    );
    assert_faults(
        &format!("{head}Number::impl Get {{\n    type Item := int\n    type Other := int\n}}"),
        &[TypeFaultTag::UnknownTraitItem],
    );
}

#[test]
fn an_associated_type_is_the_type_the_impl_gives_and_no_other() {
    assert_faults(
        &getters("f() bool => Number(value: 1).get()"),
        &[TypeFaultTag::MismatchedTypes],
    );
    assert_faults(
        &getters("g<T: Get>(x &T) int => x.get()"),
        &[TypeFaultTag::MismatchedTypes],
    );
}

#[test]
fn a_type_that_no_trait_declares_is_unknown() {
    assert_faults(
        "trait Get {\n    get(&this) This.Item\n}",
        &[TypeFaultTag::UnknownItem],
    );
    assert_faults(
        &getters("g<T: Get>(x &T) T.Other {}"),
        &[TypeFaultTag::UnknownItem],
    );
}
