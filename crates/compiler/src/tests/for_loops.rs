//! `for x in ..`: over a range and over anything that is an `Iterator` (GRAMMAR 5.5, 5.9).

use super::fault_explain::names_of;
use super::printing::prints;

#[test]
fn a_for_loop_over_a_range_stops_before_its_end() {
    prints(
        "pub main() {\n    for i in 0..3 { println(i) }\n    for i in 3..3 { println(i) }\n    for i in 5..1 { println(i) }\n}",
        "0\n1\n2\n",
    );
}

#[test]
fn an_inclusive_range_has_its_end_and_stops_at_the_largest_value() {
    prints(
        "pub main() {\n    for i in 1..=3 { println(i) }\n    for i in 254u8..=255 { println(i) }\n    for i in 3..=2 { println(i) }\n}",
        "1\n2\n3\n254\n255\n",
    );
}

#[test]
fn the_bounds_of_a_range_decide_what_is_counted() {
    prints(
        "last(n u8) u8 {\n    mut found u8 := 0\n    for i in 0..n { found = i }\n    found\n}\npub main() {\n    println(last(200))\n    for i in -2i64..1 { println(i) }\n}",
        "199\n-2\n-1\n0\n",
    );
}

#[test]
fn a_for_loop_takes_break_and_continue() {
    prints(
        "pub main() {\n    'outer: for i in 0..10 {\n        for j in 0..10 {\n            if j == 1 { continue 'outer }\n            if i == 2 { break 'outer }\n            println(i)\n        }\n    }\n    for _ in 0..2 { println(7) }\n}",
        "0\n1\n7\n7\n",
    );
}

#[test]
fn a_range_is_a_value() {
    prints(
        "pub main() {\n    mut r := 2..4\n    for i in r { println(i) }\n}",
        "2\n3\n",
    );
}

#[test]
fn a_for_loop_takes_any_iterator() {
    prints(
        "struct Down(at int)\nDown::impl Iterator {\n    type Item := int\n    next(&mut this) ?int {\n        if this.at == 0 { return .None }\n        this.at -= 1\n        Some(this.at)\n    }\n}\npub main() {\n    for i in Down(at: 3) { println(i) }\n    mut kept := Down(at: 2)\n    for i in &mut kept { println(i) }\n    println(kept.at)\n}",
        "2\n1\n0\n1\n0\n0\n",
    );
}

#[test]
fn what_is_no_iterator_is_not_looped_over() {
    assert_eq!(names_of("f() { for i in true { } }"), ["BoundNotMet"]);
}

#[test]
fn a_range_of_what_is_not_counted_is_a_value_but_no_iterator() {
    assert_eq!(names_of("f() { r := false..true }"), [""; 0]);
    assert_eq!(
        names_of("f() { for i in false..true { } }"),
        ["BoundNotMet"]
    );
}

#[test]
fn a_for_loop_takes_a_type_parameter_that_is_an_iterator() {
    prints(
        "show<I: Iterator>(it I) {\n    mut rounds := 0\n    for _ in it { rounds += 1 }\n    println(rounds)\n}\npub main() { show(2..7) }",
        "5\n",
    );
}

#[test]
fn the_iterator_is_moved_into_its_loop() {
    assert_eq!(
        names_of("f() {\n    r := 0..3\n    for i in r { }\n    for i in r { }\n}"),
        ["UseAfterMove"]
    );
}

#[test]
fn the_loops_that_are_not_built_yet_are_one_fault() {
    for source in [
        "f(xs [3]int) { for x in xs { } }",
        "f() { for x in 0..3 limit 5 { } else { } }",
    ] {
        assert_eq!(names_of(source), ["NotYetSupported"], "{source}");
    }
}

#[test]
fn a_value_on_the_break_of_a_loop_over_items_is_one_fault() {
    assert_eq!(
        names_of("f() { x := for i in 0..3 { break i } }"),
        ["BreakValueWithHead"]
    );
}

#[test]
fn the_body_of_a_loop_decides_which_integer_a_range_counts() {
    prints(
        "double(x u8) u8 => x * 2\npub main() {\n    for i in 0..3 {\n        x u8 := i\n        println(double(x))\n    }\n    r := 254..=255\n    for i in r { println(double(i - 200)) }\n}",
        "0\n2\n4\n108\n110\n",
    );
    assert_eq!(
        names_of("f() { for i in 0..3 { x u8 := i\n y u16 := i } }"),
        ["MismatchedTypes"]
    );
    assert_eq!(
        names_of("f() { for i in 0..300 { x u8 := i } }"),
        ["LiteralOutOfRange"]
    );
}

/// `filled()` gives `[4, 5]`.
const FILLED: &str =
    "filled() [dyn]int {\n    mut xs := [dyn]int.()\n    xs.push(4)\n    xs.push(5)\n    xs\n}";

fn prints_filled(main: &str, expected: &str) {
    prints(
        &format!("{FILLED}\npub main() {{\n    {main}\n}}"),
        expected,
    );
}

fn faults_filled(body: &str, expected: &[&str]) {
    let source = format!("{FILLED}\nf() {{\n    {body}\n}}");
    assert_eq!(names_of(&source), expected, "{source}");
}

#[test]
fn a_loop_over_a_borrowed_array_reads_its_elements() {
    prints_filled(
        "xs := filled()\n    for x in &xs { println(x) }\n    mut sum := 0\n    for x in &xs { sum += *x }\n    println(sum)\n    println(xs.len())",
        "4\n5\n9\n2\n",
    );
    prints(
        "show(xs &[dyn]int) { for x in xs { println(x) } }\npub main() {\n    mut xs := [dyn]int.()\n    show(&xs)\n    xs.push(1)\n    show(&xs)\n}",
        "1\n",
    );
}

#[test]
fn a_loop_over_a_mutably_borrowed_array_changes_its_elements() {
    prints_filled(
        "mut xs := filled()\n    for x in &mut xs { *x = *x * 10 }\n    for x in &xs { println(x) }",
        "40\n50\n",
    );
}

#[test]
fn a_loop_over_an_array_takes_its_elements_out() {
    prints_filled("for mut x in filled() { x += 1\n println(x) }", "5\n6\n");
    // what a `break` leaves behind is dropped with the loop, which the leftover check of `prints` sees
    prints(
        "struct Loud(n int)\nLoud::impl Drop drop(&mut this) { println(this.n) }\npub main() {\n    mut xs := [dyn]Loud.()\n    xs.push(Loud(n: 1))\n    xs.push(Loud(n: 2))\n    xs.push(Loud(n: 3))\n    for x in xs {\n        println(0)\n        break\n    }\n    println(9)\n}",
        "0\n1\n2\n3\n9\n",
    );
}

#[test]
fn an_array_keeps_its_borrow_for_as_long_as_the_loop() {
    faults_filled(
        "mut xs := filled()\n    for x in &xs { xs.push(*x) }",
        &["BorrowConflict"],
    );
    faults_filled(
        "mut xs := filled()\n    for x in &mut xs { println(xs.len())\n *x = 1 }",
        &["BorrowConflict"],
    );
    faults_filled(
        "xs := filled()\n    for x in &mut xs { }",
        &["AssignToImmutable"],
    );
    faults_filled(
        "xs := filled()\n    for x in xs { }\n    for x in xs { }",
        &["UseAfterMove"],
    );
    faults_filled(
        "mut kept := [dyn]&int.()\n    {\n        ys := filled()\n        for y in &ys { kept.push(y) }\n    }\n    println(kept.len())",
        &["BorrowOutlivesValue"],
    );
}

#[test]
fn an_element_kept_after_its_loop_keeps_the_array_borrowed() {
    for borrow in ["&xs", "&mut xs"] {
        faults_filled(
            &format!(
                "mut xs := filled()\n    mut kept := [dyn]&int.()\n    for x in {borrow} {{ kept.push(&*x) }}\n    xs.push(1)\n    println(kept.len())"
            ),
            &["BorrowConflict"],
        );
    }
}

#[test]
fn a_loop_over_an_array_of_a_type_parameter() {
    prints(
        "count<T>(xs &[dyn]T) int {\n    mut n := 0\n    for _ in xs { n += 1 }\n    n\n}\npub main() {\n    mut xs := [dyn]bool.()\n    xs.push(true)\n    xs.push(false)\n    println(count(&xs))\n}",
        "2\n",
    );
}

#[test]
fn a_loop_counts_its_items_from_zero() {
    prints(
        "pub main() {\n    for i, x in 5..8 { println(f\"{i} {x}\") }\n    xs := [dyn]u8.[7, 8, 9]\n    for i, x in &xs {\n        if i == 0 { continue }\n        at uint := i\n        println(f\"{at}:{x}\")\n    }\n}",
        "0 5\n1 6\n2 7\n1:8\n2:9\n",
    );
}

#[test]
fn a_counted_loop_takes_and_changes_its_items() {
    prints(
        "struct Noisy(n int)::{ impl Drop drop(&mut this) { println(f\"drop {this.n}\") } }\npub main() {\n    mut xs := [dyn]int.[1, 2]\n    for i, x in &mut xs { *x += int.tryFrom(i).Some{ it }.None{ 0 } }\n    for _, x in xs { println(x) }\n    for i, held in [dyn]Noisy.[Noisy(n: 3), Noisy(n: 4)] {\n        println(f\"{i} {held.n}\")\n    }\n}",
        "1\n3\n0 3\ndrop 3\n1 4\ndrop 4\n",
    );
}
