//! Array literals: `[dyn]T.[a, b]` (GRAMMAR 2.4), and `[a, b]`, a `[N]T` (5.7).

use interpreter::RunError;

use super::differential::run_main;
use super::fault_explain::names_of;
use super::printing::prints;
use super::typeck_items::compiled;

fn prints_main(items: &str, main: &str, expected: &str) {
    prints(&format!("{items}\npub main() {{\n    {main}\n}}"), expected);
}

fn faults(body: &str, expected: &[&str]) {
    let source = format!("f() {{\n    {body}\n}}");
    assert_eq!(names_of(&source), expected, "{source}");
}

#[test]
fn a_dyn_array_holds_the_items_in_order() {
    prints_main(
        "",
        "xs := [dyn]int.[1, 2, 3]\n    println(xs.len())\n    for x in &xs { println(x) }\n    println([dyn]int.[].len())",
        "3\n1\n2\n3\n0\n",
    );
}

#[test]
fn the_items_are_evaluated_from_the_left() {
    prints_main(
        "said(x int) int {\n    println(x)\n    x\n}",
        "xs := [dyn]int.[said(2), said(1)]\n    println(xs[0])",
        "2\n1\n2\n",
    );
}

#[test]
fn an_item_takes_its_type_from_the_array() {
    prints_main(
        "enum Shape(Dot, Line(int))",
        "xs := [dyn]Shape.[.Line(4), .Dot]\n    for x in &xs {\n        match x {\n            .Line(n) => println(n),\n            .Dot => println(0),\n        }\n    }\n    bytes := [dyn]u8.[255]\n    println(bytes[0])",
        "4\n0\n255\n",
    );
}

#[test]
fn an_array_may_hold_arrays() {
    prints_main(
        "",
        "xs := [dyn][dyn]int.[[dyn]int.[1], [dyn]int.[2, 3]]\n    println(xs.len() + xs[1].len())",
        "4\n",
    );
}

#[test]
fn an_item_is_checked_and_taken() {
    faults("xs := [dyn]int.[1, true]", &["MismatchedTypes"]);
    faults(
        "one := [dyn]int.[1]\n    all := [dyn][dyn]int.[one]\n    println(one.len())",
        &["UseAfterMove"],
    );
}

const SUM: &str =
    "sum(xs [&]int) int {\n    mut total := 0\n    for x in xs { total += *x }\n    total\n}";

#[test]
fn a_literal_is_a_fixed_array() {
    prints_main(
        "",
        "xs := [1, 2, 3]\n    println(xs.len())\n    println(xs[2])\n    for x in &xs { println(x) }",
        "3\n3\n1\n2\n3\n",
    );
}

#[test]
fn a_borrowed_fixed_array_is_a_slice() {
    prints_main(
        SUM,
        "xs := [1, 2, 3]\n    println(sum(&xs))\n    println(sum(&[4, 5]))\n    println(sum(&[]))\n    println(sum(&xs[1..]))\n    s [&]int := &xs\n    println(s.len())",
        "6\n9\n0\n5\n3\n",
    );
}

#[test]
fn a_fixed_array_is_changed_through_its_name() {
    prints_main(
        "change(xs [&mut]int) { xs[0] += 10 }",
        "mut xs := [1, 2]\n    xs[1] = 7\n    change(&mut xs)\n    for x in &mut xs { *x += 1 }\n    println(xs[0])\n    println(xs[1])",
        "12\n8\n",
    );
}

#[test]
fn a_fixed_array_is_a_value_of_its_written_type() {
    prints_main(
        "struct Pair(xs [2]u8)\nmade() [2]u8 => [1, 255]\nsecond(xs [2]u8) u8 => xs[1]",
        "p := Pair(xs: made())\n    println(p.xs[0])\n    println(second(p.xs))\n    nothing [0]int := []\n    println(nothing.len())",
        "1\n255\n0\n",
    );
}

#[test]
fn the_items_of_a_fixed_array_are_dropped_with_it() {
    prints_main(
        "struct Said(id int)::{\n    impl Drop drop(&mut this) { println(this.id) }\n}",
        "{\n        all := [Said(id: 1), Said(id: 2)]\n        println(all.len())\n    }\n    nested := [[dyn]int.[1], [dyn]int.[2, 3]]\n    println(nested[1].len())",
        "2\n1\n2\n2\n",
    );
}

#[test]
fn a_fixed_array_is_checked() {
    faults("xs := [1, true]", &["MismatchedTypes"]);
    faults("xs [3]int := [1, 2]", &["MismatchedTypes"]);
    faults("xs := []", &["UntypedEmptyArray"]);
    faults(
        "mut xs := [1, 2]\n    first := &xs[0]\n    xs[1] = 3\n    println(first)",
        &["BorrowConflict"],
    );
    faults("xs := [1, 2]\n    xs[0] = 3", &["AssignToImmutable"]);
    faults(
        "one := [dyn]int.[1]\n    all := [one]\n    println(one.len())",
        &["UseAfterMove"],
    );
    faults(
        "all := [[dyn]int.[1]]\n    first := all[0]",
        &["MoveOutOfBorrow"],
    );
}

#[test]
fn an_index_past_the_end_of_a_fixed_array_panics() {
    let source =
        "beyond(at uint) int {\n    xs := [1, 2]\n    xs[at]\n}\npub main() { println(beyond(2)) }";
    let (compiler, krate) = compiled(source);
    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let result = run_main(&compiler, krate, &mut output, &mut errors).expect("a `main`");
    assert_eq!(result.map(|_| ()), Err(RunError::Panicked));
}

#[test]
fn a_fixed_array_inside_another_value_is_dropped_once() {
    prints_main(
        "struct Said(id int)::{\n    impl Drop drop(&mut this) { println(this.id) }\n}\nstruct Two(all [2]Said)",
        "{\n        held := [dyn][1]Said.[[Said(id: 1)], [Said(id: 2)]]\n        two := Two(all: [Said(id: 3), Said(id: 4)])\n        println(held.len() + two.all.len())\n    }\n    println(0)",
        "4\n3\n4\n1\n2\n0\n",
    );
}
