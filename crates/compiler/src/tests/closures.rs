//! Closures, `Fn{ .. }` (GRAMMAR 3.2, 5.10). So far those that capture nothing.

use interpreter::Value;
use typeck::TypeFaultTag::{self, BoundNotMet, CannotInfer, MismatchedTypes};

use super::{interpreter::returns, typeck_items::compiled};
use faults::Faultable;

use crate::CompileFault;

/// The faults of `source`, which typeck has.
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

#[test]
fn a_closure_is_passed_where_a_bound_asks_for_one() {
    returns(
        "apply<F: Fn(int) int>(act F, v int) int => act(v)\nf() int => apply(Fn{x => x + 1}, 2)",
        Value::Int(3),
    );
    returns(
        "apply(act impl Fn(int, int) int) int => act(6, 7)\nf() int => apply(Fn{a, b => a * b})",
        Value::Int(42),
    );
    returns(
        "make(act impl Fn() int) int => act()\nf() int => make(Fn{=> 5})",
        Value::Int(5),
    );
}

#[test]
fn a_closure_without_a_name_for_its_parameter_takes_it() {
    returns(
        "apply(act impl Fn(int) int) int => act(20)\nf() int => apply(Fn{it * 2})",
        Value::Int(40),
    );
}

#[test]
fn a_closure_is_kept_in_a_local_and_called() {
    returns(
        "f() int {\n    double := Fn{a int => a * 2}\n    double(double(3))\n}",
        Value::Int(12),
    );
    // and passed on, more than once
    returns(
        "apply(act impl Fn(int) int) int => act(1)\nf() int {\n    next := Fn{a int => a + 1}\n    apply(next) + apply(next)\n}",
        Value::Int(4),
    );
}

#[test]
fn a_generic_passes_its_closure_on() {
    returns(
        "inner(act impl Fn(int) int) int => act(1)\nouter<F: Fn(int) int>(act F) int => act(2) + inner(act)\nf() int => outer(Fn{it * 10})",
        Value::Int(30),
    );
}

#[test]
fn the_result_of_a_closure_decides_a_type_parameter() {
    returns(
        "run<R>(act impl Fn() R) R => act()\nf() int => if run(Fn{=> true}) { run(Fn{=> 7}) } else { 0 }",
        Value::Int(7),
    );
    // and an argument before it decides what the closure takes
    returns(
        "with<T, R>(value T, act impl Fn(T) R) R => act(value)\nf() int => with(4, Fn{it + 1})",
        Value::Int(5),
    );
}

#[test]
fn a_return_in_a_closure_leaves_the_closure() {
    returns(
        "apply(act impl Fn(int) int) int => act(1) + 100\nf() int => apply(Fn{x => if x > 0 { return 2 }\n    3 })",
        Value::Int(102),
    );
}

#[test]
fn a_parameter_of_a_closure_needs_a_type() {
    type_faults("f() {\n    g := Fn{x => x}\n}", &[CannotInfer]);
}

#[test]
fn a_closure_has_to_be_what_the_bound_asks() {
    type_faults(
        "apply(act impl Fn(int) int) int => act(1)\nf() int => apply(3)",
        &[BoundNotMet],
    );
    type_faults(
        "apply(act impl Fn(int) int) int => act(1)\nf() int {\n    g := Fn{x bool => 1}\n    apply(g)\n}",
        &[BoundNotMet],
    );
    type_faults(
        "apply(act impl Fn(int) int) int => act(true)",
        &[MismatchedTypes],
    );
}

#[test]
fn a_closure_is_written_inside_a_closure_and_inside_a_generic() {
    returns(
        "apply(act impl Fn(int) int) int => act(1)\nf() int => apply(Fn{x => apply(Fn{it * 3}) + x})",
        Value::Int(4),
    );
    returns(
        "one<T>(value T) int {\n    pass := Fn{a int => a}\n    pass(1)\n}\nf() int => one(true) + one(2)",
        Value::Int(2),
    );
}

#[test]
fn a_closure_may_return_nothing_and_take_a_reference() {
    returns(
        "each(act impl Fn(int)) { act(1) }\nf() int {\n    each(Fn{x => {}})\n    3\n}",
        Value::Int(3),
    );
    returns(
        "read(act impl Fn(&int) int, value &int) int => act(value)\nf() int {\n    n := 7\n    read(Fn{it => *it}, &n)\n}",
        Value::Int(7),
    );
}

#[test]
fn a_method_takes_a_closure() {
    returns(
        "struct Cell(value int)\nCell::change(&this, act impl Fn(int) int) int => act(this.value)\nf() int => Cell(value: 4).change(Fn{it * 3})",
        Value::Int(12),
    );
}
