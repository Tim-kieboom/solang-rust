//! Closures, `Fn{ .. }` (GRAMMAR 3.2, 5.10, 5.25). So far those that only read what they capture.

use borrowck::MoveFaultTag::{self, BorrowConflict};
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

/// The faults of `source`, of typeck or the borrow checker, by their kind.
#[track_caller]
fn borrow_faults(source: &str, expected: &[MoveFaultTag]) {
    let (compiler, _) = compiled(source);
    let found: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Move(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect();
    assert_eq!(found, expected, "{source}");
}

#[test]
fn a_captured_auto_copy_value_is_borrowed_too() {
    // 5.25, as in Rust: what is only read is borrowed, also when it is `AutoCopy`
    borrow_faults(
        "f() int {\n    mut x := 1\n    g := Fn{=> x}\n    x = 2\n    g()\n}",
        &[BorrowConflict],
    );
    returns(
        "f() int {\n    mut x := 1\n    g := Fn{=> x}\n    n := g()\n    x = 2\n    n * 10 + x\n}",
        Value::Int(12),
    );
    returns(
        "apply(act impl Fn(int) int) int => act(1)\nf() int {\n    a := 10\n    b := 20\n    apply(Fn{it + a + b})\n}",
        Value::Int(31),
    );
}

#[test]
fn a_captured_struct_is_borrowed() {
    returns(
        "struct Point(x int, y int)\nf() int {\n    p := Point(x: 3, y: 4)\n    g := Fn{=> p.x * p.y}\n    g() + p.x\n}",
        Value::Int(15),
    );
}

#[test]
fn a_closure_in_a_closure_captures_from_further_out() {
    returns(
        "struct Point(x int)\nf() int {\n    n := 2\n    p := Point(x: 5)\n    g := Fn{=> {\n        h := Fn{=> n * p.x}\n        h()\n    }}\n    g()\n}",
        Value::Int(10),
    );
    // and a closure is captured as a value
    returns(
        "f() int {\n    n := 4\n    g := Fn{=> n}\n    h := Fn{=> g() + 1}\n    h()\n}",
        Value::Int(5),
    );
}

#[test]
fn what_a_closure_borrows_stays_borrowed_while_it_lives() {
    borrow_faults(
        "struct Point(x int)\nf() int {\n    mut p := Point(x: 1)\n    g := Fn{=> p.x}\n    p.x = 2\n    g()\n}",
        &[BorrowConflict],
    );
    // and is free again after its last use
    returns(
        "struct Point(x int)\nf() int {\n    mut p := Point(x: 1)\n    g := Fn{=> p.x}\n    n := g()\n    p.x = 2\n    n + p.x\n}",
        Value::Int(3),
    );
}

#[test]
fn what_a_closure_gives_back_of_a_capture_lives_no_longer_than_it() {
    borrow_faults(
        "struct Point(x int)\nrun<R>(act impl Fn() R) R => act()\nf() int {\n    mut p := Point(x: 1)\n    found := run(Fn{=> &p.x})\n    p.x = 2\n    *found\n}",
        &[BorrowConflict],
    );
    borrow_faults(
        "struct Point(x int)\nf() int {\n    mut p := Point(x: 1)\n    g := Fn{=> &p.x}\n    found := g()\n    p.x = 2\n    *found\n}",
        &[BorrowConflict],
    );
    // a reference to a captured number is one to the variable
    returns(
        "f() int {\n    n := 7\n    g := Fn{=> &n}\n    *g()\n}",
        Value::Int(7),
    );
    borrow_faults(
        "f() int {\n    mut n := 1\n    g := Fn{=> &n}\n    found := g()\n    n = 2\n    *found\n}",
        &[BorrowConflict],
    );
}
