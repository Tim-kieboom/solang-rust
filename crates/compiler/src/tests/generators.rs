//! Generators (GRAMMAR 5.7).

use interpreter::Value;
use typeck::TypeFaultTag::{self, MismatchedTypes, UntypedGenerator};

use super::{interpreter::returns, typeck_items::compiled};
use crate::CompileFault;
use faults::Faultable;

/// The type faults of `source`, by their kind.
#[track_caller]
fn type_faults(source: &str, expected: &[TypeFaultTag]) {
    let (compiler, _) = compiled(source);
    let found: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect();
    assert_eq!(found, expected, "{source}");
}

/// The digits of the items of `list`, in order.
const DIGITS: &str = "digits(list &[..]int) int {\n    mut all := 0\n    for it in list { all = all * 10 + *it }\n    all\n}\n";

#[test]
fn a_generator_is_an_array_of_what_its_body_gives() {
    for body in [
        "f() int {\n    list := [dyn]int.[for i in 4 => i + 1]\n    digits(&list)\n}",
        "f() int {\n    list [dyn]int := [for i in 4 => i + 1]\n    digits(&list)\n}",
        "make() [dyn]int => [for i in 4 => i + 1]\nf() int {\n    list := make()\n    digits(&list)\n}",
        "f() int {\n    source := [dyn]int.[1, 2, 3, 4]\n    list := [dyn]int.[for it in &source => *it]\n    digits(&list)\n}",
        "f() int {\n    list := [dyn]int.[for i in 1..=4 => i]\n    digits(&list)\n}",
        "f() int => digits(&[dyn]int.[for i in 4 => i + 1])",
    ] {
        returns(&format!("{DIGITS}{body}"), Value::Int(1234));
    }
}

#[test]
fn a_generator_counts_places_and_captures() {
    returns(
        &format!(
            "{DIGITS}f() int {{\n    source := [dyn]int.[5, 5, 5]\n    by := 1\n    \
             list := [dyn]int.[for i, it in &source => *it + by + int.(u8.lossy(i))]\n    digits(&list)\n}}"
        ),
        Value::Int(678),
    );
    returns(
        &format!(
            "{DIGITS}f() int {{\n    mut calls := 0\n    \
             list := [dyn]int.[for _ in 3 => {{\n        calls += 1\n        calls\n    }}]\n    digits(&list) * 10 + calls\n}}"
        ),
        Value::Int(1233),
    );
}

#[test]
fn the_short_form_gathers_the_items() {
    for body in [
        "f() int {\n    list := [dyn]int.[for 4]\n    digits(&list)\n}",
        "f() int {\n    source := [dyn]int.[0, 1, 2, 3, 4]\n    list := [dyn]int.[for source.iter().filter(Fn{**it < 4}).map(Fn{*it})]\n    digits(&list)\n}",
    ] {
        returns(&format!("{DIGITS}{body}"), Value::Int(123));
    }
}

#[test]
fn a_generator_makes_an_owned_slice_too() {
    // nothing reads a `[]T` yet (no `len`, index or loop), so this only checks that it is made and dropped
    returns(
        "f() int {\n    list []int := [for i in 4 => i]\n    4\n}",
        Value::Int(4),
    );
}

#[test]
fn a_generator_needs_a_type() {
    type_faults(
        "f() {\n    list := [for i in 3 => i]\n}",
        &[UntypedGenerator],
    );
}

#[test]
fn a_generator_gives_what_the_array_holds() {
    type_faults(
        "f() {\n    list := [dyn]int.[for i in 3 => true]\n}",
        &[MismatchedTypes],
    );
}

#[test]
fn an_integer_is_looped_over_from_zero() {
    returns(
        "f() int {\n    mut all := 0\n    n := 4\n    for i in n { all = all * 10 + i }\n    for i, it in 3 { all = all * 10 + it + int.(u8.lossy(i)) }\n    all\n}",
        Value::Int(123024),
    );
}
