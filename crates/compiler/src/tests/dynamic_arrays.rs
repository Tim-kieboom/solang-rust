//! `[dyn]T` (GRAMMAR 2.4 and 3.3): the growable array, a struct of `std` whose `push` and `pop` are sol.

use borrowck::MoveFaultTag;
use faults::Faultable;
use interpreter::RunError;
use typeck::TypeFaultTag;

use super::{differential::run_main, printing::prints, typeck_items::compiled};
use crate::CompileFault;

#[test]
fn a_new_array_is_empty() {
    prints(
        "pub main() {\n    xs := [dyn]int.()\n    println(xs.len())\n    println(xs.isEmpty())\n}",
        "0\ntrue\n",
    );
}

#[test]
fn pushed_values_are_popped_in_reverse() {
    prints(
        "pub main() {\n    mut xs := [dyn]int.()\n    mut i := 0\n    for i < 20 {\n        xs.push(i * i)\n        i += 1\n    }\n    println(xs.len())\n    println(xs.isNotEmpty())\n    mut sum := 0\n    for xs.isNotEmpty() {\n        if xs.pop() is Some(value) {\n            sum = sum * 1 + value\n        }\n    }\n    println(sum)\n    println(xs.pop() is None)\n}",
        "20\ntrue\n2470\ntrue\n",
    );
    prints(
        "pub main() {\n    mut xs := [dyn]u8.()\n    xs.push(1)\n    xs.push(2)\n    if xs.pop() is Some(last) {\n        println(last)\n    }\n    xs.push(3)\n    if xs.pop() is Some(last) {\n        println(last)\n    }\n    println(xs.len())\n}",
        "2\n3\n1\n",
    );
}

#[test]
fn an_array_holds_any_type() {
    prints(
        "struct Point(x int, y int)\npub main() {\n    mut points := [dyn]Point.()\n    points.push(Point(x: 1, y: 2))\n    points.push(Point(x: 3, y: 4))\n    if points.pop() is Some(point) {\n        println(point.x * 10 + point.y)\n    }\n    mut words := [dyn]&str.()\n    words.push(\"sol\")\n    if words.pop() is Some(word) {\n        println(word)\n    }\n    mut rows := [dyn][dyn]int.()\n    mut row := [dyn]int.()\n    row.push(5)\n    rows.push(row)\n    if rows.pop() is Some(mut last) {\n        println(last.len())\n    }\n}",
        "34\nsol\n1\n",
    );
}

#[test]
fn an_array_is_lent_to_a_function() {
    prints(
        "fill(xs &mut [dyn]int) {\n    xs.push(1)\n    xs.push(2)\n}\ncount(xs &[dyn]int) uint => xs.len()\npub main() {\n    mut xs := [dyn]int.()\n    fill(&mut xs)\n    println(count(&xs))\n}",
        "2\n",
    );
}

#[test]
fn an_array_is_changed_only_when_it_is_mutable() {
    let source = "f() {\n    xs := [dyn]int.()\n    xs.push(1)\n}";
    let (compiler, _) = compiled(source);
    let found: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(found, [TypeFaultTag::AssignToImmutable], "{source}");
}

#[test]
fn an_array_that_was_moved_is_not_used_again() {
    let source = "f() {\n    mut a := [dyn]int.()\n    mut b := a\n    a.push(1)\n}";
    let (compiler, _) = compiled(source);
    let found: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Move(fault) => fault.kind().tag(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(found, [MoveFaultTag::UseAfterMove], "{source}");
}

#[test]
fn an_element_is_removed_and_the_rest_move_down() {
    prints(
        "pub main() {\n    mut xs := [dyn]str.()\n    xs.push(\"a\".copy)\n    xs.push(\"b\".copy)\n    xs.push(\"c\".copy)\n    xs.push(\"d\".copy)\n    println(xs.remove(1))\n    println(xs.removeFirst())\n    println(xs.len())\n    println(&xs[0])\n    println(xs.remove(1))\n    println(&xs[0])\n}",
        "b\na\n2\nc\nd\nc\n",
    );
}

/// Runs a `main` of `main`, which panics on an index.
fn panics_on_index(main: &str) {
    let source = format!("pub main() {{\n    {main}\n}}");
    let (compiler, krate) = compiled(&source);
    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let result = run_main(&compiler, krate, &mut output, &mut errors).expect("a `main`");
    assert_eq!(result.map(|_| ()), Err(RunError::Panicked), "{source}");
    assert_eq!(String::from_utf8_lossy(&errors), "index out of range\n");
}

#[test]
fn nothing_is_removed_past_the_end() {
    panics_on_index("mut xs := [dyn]int.()\n    println(xs.removeFirst())");
    panics_on_index("mut xs := [dyn]int.()\n    xs.push(1)\n    println(xs.remove(1))");
}

#[test]
fn a_cleared_array_is_used_again() {
    prints(
        "pub main() {\n    mut xs := [dyn]str.()\n    xs.push(\"a\".copy)\n    xs.push(\"b\".copy)\n    xs.clear()\n    println(xs.len())\n    xs.push(\"c\".copy)\n    println(&xs[0])\n}",
        "0\nc\n",
    );
}

#[test]
fn reserved_room_is_not_asked_for_again() {
    prints(
        "pub main() {\n    mut xs := [dyn]int.()\n    xs.reserve(10)\n    room := xs.cap()\n    for i in 0..10 {\n        xs.push(i)\n    }\n    println(room >= 10uint)\n    println(xs.cap() == room)\n    xs.reserve(0)\n    println(xs.cap() == room)\n    xs.reserve(1)\n    println(xs.cap() >= 11uint)\n}",
        "true\ntrue\ntrue\ntrue\n",
    );
}
