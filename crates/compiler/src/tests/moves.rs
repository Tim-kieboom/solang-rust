//! Moves (GRAMMAR 5.6, 5.15, 5.16): a value that is not `AutoClone` is moved where it is read, and what was
//! moved is not used again.

use borrowck::MoveFaultTag;
use faults::Faultable;

use super::{printing::prints, typeck_items::compiled};
use crate::CompileFault;

/// Types and functions that move: `Held` is not `AutoClone`.
const HELD: &str = "struct Held(value int)\nstruct Pair(left Held, right Held)\ntake(held Held) {}\nmake() Held => Held(value: 1)\n";

fn move_faults(source: &str) -> Vec<MoveFaultTag> {
    let (compiler, _) = compiled(source);
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Move(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect()
}

#[track_caller]
fn clean(body: &str) {
    assert_eq!(move_faults(&format!("{HELD}{body}")), [], "{body}");
}

#[track_caller]
fn refused(body: &str, expected: MoveFaultTag) {
    assert_eq!(move_faults(&format!("{HELD}{body}")), [expected], "{body}");
}

#[track_caller]
fn used_after_move(body: &str) {
    refused(body, MoveFaultTag::UseAfterMove);
}

#[track_caller]
fn moved_out_of_borrow(body: &str) {
    refused(body, MoveFaultTag::MoveOutOfBorrow);
}

#[test]
fn a_value_that_was_moved_is_not_used_again() {
    used_after_move("f() {\n    a := make()\n    take(a)\n    take(a)\n}");
    used_after_move("f() {\n    a := make()\n    b := a\n    c := a\n}");
    used_after_move("f() int {\n    a := make()\n    take(a)\n    a.value\n}");
    used_after_move("f() {\n    a := make()\n    take(a)\n    r := &a\n}");
    used_after_move("f(a Held) {\n    b := Pair(left: a, right: a)\n}");
    used_after_move("f(mut a Held) {\n    take(a)\n    a.value = 2\n}");
    used_after_move("f() {\n    xs := [dyn]int.()\n    ys := xs\n    n := xs.len()\n}");
}

#[test]
fn a_move_on_one_way_here_counts() {
    used_after_move(
        "f(c bool) {\n    a := make()\n    if c {\n        take(a)\n    }\n    take(a)\n}",
    );
    used_after_move(
        "f() {\n    a := make()\n    mut i := 0\n    for i < 3 {\n        take(a)\n        i += 1\n    }\n}",
    );
    clean(
        "f(c bool) {\n    a := make()\n    if c {\n        take(a)\n    } else {\n        take(a)\n    }\n}",
    );
    clean(
        "f(c bool) int {\n    a := make()\n    if c {\n        take(a)\n        return 0\n    }\n    a.value\n}",
    );
}

#[test]
fn what_is_assigned_again_is_used_again() {
    clean("f() {\n    mut a := make()\n    take(a)\n    a = make()\n    take(a)\n}");
    clean(
        "f() {\n    mut i := 0\n    for i < 3 {\n        a := make()\n        take(a)\n        i += 1\n    }\n}",
    );
    clean(
        "f() {\n    mut a := make()\n    mut i := 0\n    for i < 3 {\n        take(a)\n        a = make()\n        i += 1\n    }\n}",
    );
}

#[test]
fn a_field_is_moved_by_itself() {
    clean("f(p Pair) {\n    take(p.left)\n    take(p.right)\n}");
    used_after_move("f(p Pair) {\n    take(p.left)\n    take(p.left)\n}");
    used_after_move("g(p Pair) {}\nf(p Pair) {\n    take(p.left)\n    g(p)\n}");
    used_after_move("g(p Pair) {}\nf(p Pair) {\n    g(p)\n    take(p.right)\n}");
}

#[test]
fn what_is_auto_clone_is_copied() {
    clean(
        "struct Copied(value int)::{ impl AutoClone {} }\ng(c Copied) {}\nf(c Copied) {\n    g(c)\n    g(c)\n}",
    );
    clean(
        "g(a int, b &str, c ?int) {}\nf(a int, b &str, c ?int) {\n    g(a, b, c)\n    g(a, b, c)\n}",
    );
    clean("g(a &Held) {}\nf(a &Held) {\n    g(a)\n    g(a)\n}");
}

#[test]
fn a_mutable_reference_is_lent_again() {
    // until the borrows are checked (slice 3, step 6)
    clean("g(a &mut Held) {}\nf(a &mut Held) {\n    g(a)\n    g(a)\n    a.value = 3\n}");
}

#[test]
fn a_method_that_takes_this_by_value_moves_it() {
    let methods = "Held::{\n    end(this) {}\n    peek(&this) int => this.value\n}\n";
    used_after_move(&format!(
        "{methods}f(a Held) {{\n    a.end()\n    a.end()\n}}"
    ));
    clean(&format!(
        "{methods}f(a Held) {{\n    x := a.peek()\n    y := a.peek()\n    a.end()\n}}"
    ));
    moved_out_of_borrow(&format!("{methods}f(a &Held) {{\n    a.end()\n}}"));
}

#[test]
fn a_pattern_that_binds_by_value_moves() {
    used_after_move("f(a ?Held) {\n    if a is Some(held) {}\n    if a is Some(held) {}\n}");
    clean("f(a ?Held) {\n    if a is Some(_) {}\n    if a is Some(held) {}\n}");
    clean("f(a &?Held) {\n    if a is Some(held) {}\n    if a is Some(held) {}\n}");
}

#[test]
fn nothing_is_moved_out_of_what_is_borrowed() {
    moved_out_of_borrow("f(a &Held) {\n    b := *a\n}");
    moved_out_of_borrow("f(p &Pair) {\n    take(p.left)\n}");
    moved_out_of_borrow("f(p &mut Pair) {\n    take(p.left)\n}");
    moved_out_of_borrow(
        "f() {\n    mut xs := [dyn]Held.()\n    xs.push(make())\n    a := xs[0]\n}",
    );
    moved_out_of_borrow(
        "f(a &?Held) {\n    match *a {\n        Some(held) => take(held)\n        None => {}\n    }\n}",
    );
    clean(
        "f() {\n    mut xs := [dyn]Held.()\n    xs.push(make())\n    a := &xs[0]\n    n := xs[0].value\n    xs[0] = make()\n}",
    );
}

#[test]
fn a_box_is_moved_out_of_as_a_local_is() {
    clean("f(p *Held) {\n    take(*p)\n}");
    clean("f(p **Held) {\n    take(**p)\n}");
    used_after_move("f(p *Held) {\n    take(*p)\n    take(*p)\n}");
    used_after_move("f(p *Held) {\n    take(*p)\n    n := p.value\n}");
    moved_out_of_borrow("f(p &*Held) {\n    take(**p)\n}");
}

#[test]
fn a_guard_sees_the_bindings_by_reference() {
    // GRAMMAR 5.6: "The guard sees the arm's bindings by reference and cannot move them"
    clean(
        "look(held &Held) bool => held.value > 0\nf() {\n    match Some(make()) {\n        .Some(held) if look(&held) => take(held),\n        .Some(other) => take(other),\n        None => {}\n    }\n}",
    );
    moved_out_of_borrow(
        "keep(held Held) bool => true\nf() {\n    match Some(make()) {\n        .Some(held) if keep(held) => {}\n        _ => {}\n    }\n}",
    );
}

#[test]
fn a_moved_value_is_still_there_to_run() {
    prints(
        "struct Held(value int)\ntake(held Held) int => held.value\npub main() {\n    mut all := [dyn]Held.()\n    all.push(Held(value: 4))\n    all.push(Held(value: 5))\n    mut sum := 0\n    for all.isNotEmpty() {\n        if all.pop() is Some(held) {\n            sum += take(held)\n        }\n    }\n    println(sum)\n}",
        "9\n",
    );
}

#[test]
fn a_comparison_borrows_both_sides() {
    // GRAMMAR 5.15: `==` and `<` take their operands by reference and never move them
    clean(
        "Held::impl PartialEq eq(&this, other &Held) bool => this.value == other.value\nf(a Held) {\n    x := a == Held(value: 1)\n    y := a != Held(value: 2)\n    z := Held(value: 3) == a\n    take(a)\n}",
    );
}

#[test]
fn a_struct_update_moves_the_fields_it_takes() {
    // GRAMMAR 5.36
    clean("f(a Pair) {\n    b := Pair(left: make(), ..a)\n    take(a.left)\n}");
    used_after_move("f(a Pair) {\n    b := Pair(left: make(), ..a)\n    take(a.right)\n}");
}

#[test]
fn a_question_mark_moves_what_it_takes_the_value_of() {
    used_after_move(
        "f(a Res<Held, int>) Res<int, int> {\n    x := a?\n    y := a?\n    Ok(x.value)\n}",
    );
}
