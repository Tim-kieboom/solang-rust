//! `a[i]` (GRAMMAR 5.9 and 5.15) on `[dyn]T`, whose methods for it are sol.

use faults::Faultable;
use interpreter::RunError;
use typeck::TypeFaultTag;

use super::{interpreter::assert_run, printing::prints, typeck_items::compiled};
use crate::CompileFault;

/// `xs` with the values 10, 20 and 30.
const THREE: &str = "mut xs := [dyn]int.()\n    xs.push(10)\n    xs.push(20)\n    xs.push(30)";

fn type_faults(source: &str) -> Vec<TypeFaultTag> {
    let (compiler, _) = compiled(source);
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn an_element_is_read() {
    prints(
        &format!(
            "pub main() {{\n    {THREE}\n    mut i := 1uint\n    println(xs[0])\n    println(xs[i])\n    println(xs[i + 1] + xs[0])\n}}"
        ),
        "10\n20\n40\n",
    );
}

#[test]
fn an_element_is_written() {
    prints(
        &format!(
            "pub main() {{\n    {THREE}\n    xs[0] = 1\n    xs[1] += 2\n    println(xs[0])\n    println(xs[1])\n}}"
        ),
        "1\n22\n",
    );
}

#[test]
fn an_element_is_lent() {
    prints(
        &format!(
            "add(value &mut int) {{\n    *value += 1\n}}\npub main() {{\n    {THREE}\n    add(&mut xs[2])\n    last := &xs[2]\n    println(*last)\n}}"
        ),
        "31\n",
    );
}

#[test]
fn a_field_and_a_method_of_an_element() {
    prints(
        "struct Point(x int, y int)\nPoint::{\n    double(&mut this) {\n        this.x = this.x * 2\n    }\n}\npub main() {\n    mut points := [dyn]Point.()\n    points.push(Point(x: 1, y: 2))\n    points[0].y = 7\n    points[0].double()\n    println(points[0].x)\n    println(points[0].y)\n    mut rows := [dyn][dyn]int.()\n    rows.push([dyn]int.())\n    rows[0].push(5)\n    rows[0][0] += 1\n    println(rows[0][0])\n    println(rows[0].len())\n}",
        "2\n7\n6\n1\n",
    );
}

#[test]
fn an_array_behind_a_reference_is_indexed() {
    prints(
        &format!(
            "first(xs &[dyn]int) int => xs[0]\nset(xs &mut [dyn]int) {{\n    xs[0] = 4\n}}\npub main() {{\n    {THREE}\n    set(&mut xs)\n    println(first(&xs))\n}}"
        ),
        "4\n",
    );
}

#[test]
fn an_index_past_the_end_panics() {
    assert_run(
        &format!("f() int {{\n    {THREE}\n    xs[3]\n}}"),
        Err(RunError::Panicked),
    );
    assert_run(
        &format!("f() int {{\n    {THREE}\n    xs[3] = 1\n    0\n}}"),
        Err(RunError::Panicked),
    );
}

#[test]
fn an_element_is_changed_only_when_the_array_is_mutable() {
    // GRAMMAR has no fault name for it
    assert_eq!(
        type_faults("f() {\n    xs := [dyn]int.()\n    xs[0] = 1\n}"),
        [TypeFaultTag::NotYetSupported]
    );
    assert_eq!(
        type_faults("f(xs &[dyn]int) {\n    xs[0] += 1\n}"),
        [TypeFaultTag::NotYetSupported]
    );
}

#[test]
fn what_has_no_impl_is_not_indexed() {
    // GRAMMAR has no fault name for it
    assert_eq!(
        type_faults("f() {\n    x := 1\n    y := x[0]\n}"),
        [TypeFaultTag::NotYetSupported]
    );
}

#[test]
fn the_methods_of_indexing_are_not_called_by_name() {
    assert_eq!(
        type_faults("f() {\n    xs := [dyn]int.()\n    y := xs.index(0)\n}"),
        [TypeFaultTag::PrivateItem]
    );
}

#[test]
fn an_array_of_a_type_parameter_is_indexed() {
    prints(
        &format!(
            "first<T: AutoCopy>(xs &[dyn]T) T => xs[0]\nreplace<T>(xs &mut [dyn]T, value T) {{\n    xs[0] = value\n}}\npub main() {{\n    {THREE}\n    replace(&mut xs, 3)\n    println(first(&xs))\n}}"
        ),
        "3\n",
    );
}

#[test]
fn an_index_is_evaluated_once() {
    prints(
        &format!(
            "next(at &mut uint) uint {{\n    *at += 1\n    *at - 1\n}}\npub main() {{\n    {THREE}\n    mut at := 0uint\n    xs[next(&mut at)] += 5\n    xs[next(&mut at)] = 7\n    println(at)\n    println(xs[0])\n    println(xs[1])\n}}"
        ),
        "2\n15\n7\n",
    );
}

#[test]
fn elements_are_swapped() {
    prints(
        &format!(
            "pub main() {{\n    {THREE}\n    held := xs[0]\n    xs[0] = xs[2]\n    xs[2] = held\n    println(xs[0])\n    println(xs[2])\n}}"
        ),
        "30\n10\n",
    );
}

#[test]
fn an_index_is_a_uint() {
    assert_eq!(
        type_faults("f() {\n    xs := [dyn]int.()\n    i := 0int\n    y := xs[i]\n}").len(),
        1
    );
}
