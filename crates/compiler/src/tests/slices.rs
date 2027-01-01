//! `[&]T` and `[&mut]T`: what a borrowed array turns into, how its elements are reached, and loops over it
//! (GRAMMAR 3.3, 5.15).

use interpreter::RunError;

use super::differential::run_main;
use super::fault_explain::names_of;
use super::printing::prints;
use super::typeck_items::compiled;

/// `filled()` gives `[4, 5]`.
const FILLED: &str =
    "filled() [dyn]int {\n    mut xs := [dyn]int.()\n    xs.push(4)\n    xs.push(5)\n    xs\n}";

fn prints_filled(items: &str, main: &str, expected: &str) {
    prints(
        &format!("{FILLED}\n{items}\npub main() {{\n    {main}\n}}"),
        expected,
    );
}

fn faults_filled(items: &str, body: &str, expected: &[&str]) {
    let source = format!("{FILLED}\n{items}\nf() {{\n    {body}\n}}");
    assert_eq!(names_of(&source), expected, "{source}");
}

const SUM: &str =
    "sum(xs [&]int) int {\n    mut total := 0\n    for x in xs { total += *x }\n    total\n}";

#[test]
fn a_borrowed_array_is_passed_as_a_slice() {
    prints_filled(
        SUM,
        "xs := filled()\n    println(sum(&xs))\n    r := &xs\n    println(sum(&r))\n    mut empty := [dyn]int.()\n    println(sum(&empty))",
        "9\n9\n0\n",
    );
}

#[test]
fn a_slice_is_made_where_a_type_names_it() {
    prints_filled(
        "struct Held&(items [&]int)\nall(xs &[dyn]int) [&]int => xs",
        "xs := filled()\n    h := Held(items: &xs)\n    s [&]int := &xs\n    println(h.items.len() + s.len() + all(&xs).len())",
        "6\n",
    );
}

#[test]
fn the_elements_of_a_slice_are_read_by_their_index() {
    prints_filled(
        "second(xs [&]int) int => xs[1]",
        "xs := filled()\n    println(second(&xs))",
        "5\n",
    );
}

/// Runs `items` and a `main` of `main`, which panics with `message`.
fn panics_filled(items: &str, main: &str, message: &str) {
    let source = format!("{FILLED}\n{items}\npub main() {{\n    {main}\n}}");
    let (compiler, krate) = compiled(&source);
    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let result = run_main(&compiler, krate, &mut output, &mut errors).expect("a `main`");
    assert_eq!(result.map(|_| ()), Err(RunError::Panicked), "{source}");
    assert_eq!(String::from_utf8_lossy(&errors), format!("{message}\n"));
}

#[test]
fn an_index_past_the_end_of_a_slice_panics() {
    panics_filled(
        "beyond(xs [&]int) int => xs[2]",
        "xs := filled()\n    println(beyond(&xs))",
        "index out of range",
    );
}

#[test]
fn a_mutable_slice_changes_the_array() {
    prints_filled(
        "change(xs [&mut]int) {\n    xs[0] = 7\n    for x in xs { *x += 1 }\n}",
        "mut xs := filled()\n    change(&mut xs)\n    println(xs[0])\n    println(xs[1])",
        "8\n6\n",
    );
    faults_filled("g(xs [&]int) { xs[0] = 7 }", "", &["AssignToImmutable"]);
}

#[test]
fn a_slice_keeps_its_array_borrowed() {
    faults_filled(
        "",
        "mut xs := filled()\n    s [&]int := &xs\n    xs.push(1)\n    println(s.len())",
        &["BorrowConflict"],
    );
    faults_filled(
        "",
        "mut xs := filled()\n    mut kept := [dyn]&int.()\n    s [&]int := &xs\n    for x in s { kept.push(x) }\n    xs.push(1)\n    println(kept.len())",
        &["BorrowConflict"],
    );
    faults_filled(
        "first(xs [&]int) &int => &xs[0]",
        "mut xs := filled()\n    x := first(&xs)\n    xs.push(1)\n    println(x)",
        &["BorrowConflict"],
    );
}

#[test]
fn a_slice_decides_what_a_type_parameter_is() {
    prints_filled(
        "first<T>(xs [&]T) &T => &xs[0]",
        "xs := filled()\n    println(first(&xs))",
        "4\n",
    );
}

#[test]
fn a_slice_behind_a_reference_is_looped_over_and_indexed() {
    prints_filled(
        "",
        "xs := filled()\n    s [&]int := &xs\n    r := &s\n    println(r[1])\n    for x in &s { println(x) }",
        "5\n4\n5\n",
    );
}

#[test]
fn a_mutable_slice_is_alone() {
    faults_filled(
        "",
        "mut xs := filled()\n    s [&mut]int := &mut xs\n    println(xs.len())\n    s[0] = 1",
        &["BorrowConflict"],
    );
    faults_filled(
        "",
        "mut xs := filled()\n    s [&mut]int := &mut xs\n    first := &s[0]\n    s[0] = 1\n    println(first)",
        &["BorrowConflict"],
    );
}

#[test]
fn a_range_takes_a_part_of_an_array() {
    prints_filled(
        SUM,
        "xs := filled()\n    println(sum(&xs[1..]))\n    println(sum(&xs[..1]))\n    println(sum(&xs[..]))\n    println(sum(&xs[0..=1]))\n    println(sum(&xs[..=0]))\n    println(sum(&xs[2..]))\n    println(sum(&xs[1..1]))",
        "5\n4\n9\n9\n4\n0\n0\n",
    );
}

#[test]
fn a_part_of_a_slice_is_a_slice() {
    prints_filled(
        "",
        "xs := filled()\n    s [&]int := &xs\n    tail := &s[1..]\n    println(tail[0])\n    println(tail[..].len())\n    println(s[..1].len())\n    for x in &xs[1..] { println(x) }",
        "5\n1\n1\n5\n",
    );
}

#[test]
fn a_part_of_an_array_is_changed_through_it() {
    prints_filled(
        "change(xs [&mut]int) { xs[0] = 7 }",
        "mut xs := filled()\n    change(&mut xs[1..])\n    println(xs[1])\n    part := &mut xs[..]\n    change(&mut part[..1])\n    println(xs[0])",
        "7\n7\n",
    );
}

#[test]
fn a_range_past_the_end_panics() {
    for range in ["..3", "3..", "..=2", "1..0"] {
        panics_filled(
            "",
            &format!("xs := filled()\n    println(xs[{range}].len())"),
            "range out of bounds",
        );
    }
}

#[test]
fn a_range_takes_a_part_of_a_text() {
    prints_filled(
        "tail(text &str, from uint) &str => &text[from..]",
        "text := \"hello\"\n    println(&text[1..3])\n    println(tail(text, 3))\n    println(text[..=0].len())",
        "el\nlo\n1\n",
    );
}

#[test]
fn a_text_is_not_cut_inside_a_char() {
    panics_filled(
        "",
        "text := \"é\"\n    println(&text[..1])",
        "not on a char boundary",
    );
    panics_filled(
        "",
        "text := \"ab\"\n    println(&text[..3])",
        "range out of bounds",
    );
}

#[test]
fn a_part_keeps_its_array_borrowed_and_needs_a_reference() {
    faults_filled(
        "",
        "mut xs := filled()\n    part := &xs[1..]\n    xs.push(1)\n    println(part.len())",
        &["BorrowConflict"],
    );
    faults_filled(
        "",
        "xs := filled()\n    part := &mut xs[1..]",
        &["AssignToImmutable"],
    );
    faults_filled("", "xs := filled()\n    part := xs[1..]", &["UnsizedValue"]);
}

#[test]
fn text_read_from_bytes_borrows_them() {
    faults_filled(
        "",
        "mut bytes := [dyn]u8.()\n    bytes.push(97u8)\n    text := str.fromUtf8(&bytes)\n    bytes.push(98u8)\n    println(text is None)",
        &["BorrowConflict"],
    );
}
