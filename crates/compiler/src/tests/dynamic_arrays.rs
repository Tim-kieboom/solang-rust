//! `[dyn]T` (GRAMMAR 2.4 and 3.3): the growable array, a struct of `std` whose `push` and `pop` are sol.

use borrowck::MoveFaultTag;
use faults::Faultable;
use typeck::TypeFaultTag;

use super::{printing::prints, typeck_items::compiled};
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
    // GRAMMAR has no fault name for it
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
    assert_eq!(found, [TypeFaultTag::NotYetSupported], "{source}");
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
