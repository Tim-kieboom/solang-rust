//! Array literals: `[dyn]T.[a, b]` (GRAMMAR 2.4).

use super::fault_explain::names_of;
use super::printing::prints;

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
