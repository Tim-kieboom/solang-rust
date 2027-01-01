//! Borrow conflicts (GRAMMAR 3.1, the rules being Rust's): nothing else uses what a `&mut` borrows, what is
//! borrowed is not changed or moved, and a borrow ends at its last use.

use borrowck::MoveFaultTag;
use faults::Faultable;

use super::typeck_items::compiled;
use crate::CompileFault;

/// `Held` is not `AutoClone`, and `Bag` gives references into itself.
const HELD: &str = "struct Held(value int)\nstruct Pair(left int, right int)\nstruct View&(held &Held)\nstruct Bag(items [dyn]int)::{\n    first(&this) &int => &this.items[0]\n}\ntake(held Held) {}\nmake() Held => Held(value: 1)\nbump(n &mut int) { *n += 1 }\nboth(a &mut int, b &int) {}\n";

#[track_caller]
fn faults(body: &str) -> Vec<MoveFaultTag> {
    let source = format!("{HELD}{body}");
    let (compiler, _) = compiled(&source);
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
    assert_eq!(faults(body), [], "{body}");
}

#[track_caller]
fn conflicts(body: &str) {
    assert_eq!(faults(body), [MoveFaultTag::BorrowConflict], "{body}");
}

#[track_caller]
fn moved_while_borrowed(body: &str) {
    assert_eq!(faults(body), [MoveFaultTag::MoveWhileBorrowed], "{body}");
}

#[test]
fn nothing_is_beside_a_mutable_borrow() {
    conflicts("f() {\n    mut x := 1\n    a := &mut x\n    b := &x\n    println(*a + *b)\n}");
    conflicts("f() {\n    mut x := 1\n    a := &x\n    b := &mut x\n    println(*a + *b)\n}");
    conflicts("f() {\n    mut x := 1\n    a := &mut x\n    b := &mut x\n    println(*a + *b)\n}");
    conflicts("f() {\n    mut x := 1\n    a := &mut x\n    y := x\n    *a = y\n}");
    conflicts("f() {\n    mut x := 1\n    both(&mut x, &x)\n}");
}

#[test]
fn what_is_borrowed_is_not_changed() {
    conflicts("f() {\n    mut x := 1\n    a := &x\n    x = 2\n    println(*a)\n}");
    conflicts(
        "f(c bool) {\n    mut x := 1\n    a := &x\n    if c {\n        x = 2\n    }\n    println(*a)\n}",
    );
    conflicts(
        "f() {\n    mut x := 1\n    mut y := 1\n    mut last := &y\n    for x < 3 {\n        println(*last)\n        last = &x\n        x += 1\n    }\n}",
    );
    conflicts(
        "f() {\n    mut h := make()\n    v := View(held: &h)\n    h.value = 2\n    println(v.held.value)\n}",
    );
    conflicts(
        "f() {\n    mut p := Pair(left: 1, right: 2)\n    a := &p.left\n    p = Pair(left: 3, right: 4)\n    println(*a)\n}",
    );
}

#[test]
fn what_a_call_gives_back_borrows_what_it_was_given() {
    conflicts(
        "f() {\n    mut xs := [dyn]int.()\n    xs.push(1)\n    a := &xs[0]\n    xs.push(2)\n    println(*a)\n}",
    );
    conflicts(
        "f() {\n    mut bag := Bag(items: [dyn]int.())\n    bag.items.push(1)\n    a := bag.first()\n    bag.items.push(2)\n    println(*a)\n}",
    );
}

#[test]
fn a_mutable_reference_that_is_lent_is_not_used_beside_it() {
    conflicts("f() {\n    mut x := 1\n    r := &mut x\n    s := r\n    *r = 2\n    *s = 3\n}");
    conflicts(
        "f() {\n    mut x := 1\n    r := &mut x\n    s := &mut *r\n    *r = 2\n    *s = 3\n}",
    );
}

#[test]
fn what_is_borrowed_is_not_moved() {
    moved_while_borrowed(
        "f() {\n    h := make()\n    r := &h\n    take(h)\n    println(r.value)\n}",
    );
    moved_while_borrowed(
        "f() {\n    h := make()\n    r := &h\n    drop(h)\n    println(r.value)\n}",
    );
}

#[test]
fn a_borrow_ends_at_its_last_use() {
    clean(
        "f() {\n    mut x := 1\n    a := &mut x\n    *a = 2\n    b := &x\n    println(*b)\n    x = 3\n}",
    );
    clean(
        "f() {\n    mut x := 1\n    mut y := 2\n    mut a := &x\n    a = &y\n    x = 3\n    println(*a)\n}",
    );
    clean(
        "f() {\n    mut x := 1\n    for x < 3 {\n        r := &mut x\n        *r += 1\n    }\n    println(x)\n}",
    );
    clean("f() {\n    h := make()\n    r := &h\n    println(r.value)\n    take(h)\n}");
}

#[test]
fn what_does_not_overlap_may_be_borrowed_together() {
    clean(
        "f() {\n    mut p := Pair(left: 1, right: 2)\n    a := &mut p.left\n    b := &mut p.right\n    *a += *b\n}",
    );
    clean("f() {\n    mut x := 1\n    a := &x\n    b := &x\n    println(*a + *b + x)\n}");
}

#[test]
fn a_mutable_reference_is_lent_for_a_while() {
    clean("f(n &mut int) {\n    bump(n)\n    bump(n)\n    *n += 1\n}");
    clean(
        "f() {\n    mut x := 1\n    r := &mut x\n    s := &mut *r\n    *s = 2\n    *r = 3\n    println(x)\n}",
    );
}

#[test]
fn a_value_that_is_no_reference_borrows_nothing() {
    clean(
        "f() {\n    mut bag := Bag(items: [dyn]int.())\n    bag.items.push(1)\n    n := *bag.first()\n    length := bag.items.len()\n    bag.items.push(n)\n    println(n)\n    println(length)\n}",
    );
}

#[test]
fn a_method_takes_this_after_its_arguments_were_read() {
    // two-phase borrows
    clean("f() {\n    mut xs := [dyn]uint.()\n    xs.push(xs.len())\n}");
    clean("f() {\n    mut p := Pair(left: 1, right: 2)\n    p.left += p.left\n}");
}

#[test]
fn what_is_read_through_a_reference_first_is_done_with_it() {
    clean("f() {\n    mut a := 1\n    r := &mut a\n    *r = 5\n    println(*r + a)\n}");
    conflicts("f() {\n    mut a := 1\n    r := &mut a\n    *r = 5\n    println(a + *r)\n}");
}

#[test]
fn ordinary_code_is_not_refused() {
    clean(
        "f() {\n    mut xs := [dyn]int.()\n    xs.push(1)\n    mut i := 0\n    for i < 3 {\n        xs.push(xs[0] + i)\n        i += 1\n    }\n    xs[0] = xs[1] + xs[2]\n    xs[0] += xs[1]\n}",
    );
    clean(
        "f() {\n    mut xs := [dyn]Held.()\n    xs.push(make())\n    if xs.pop() is Some(held) {\n        xs.push(held)\n    }\n}",
    );
    clean(
        "pick<T>(xs &mut [dyn]T, value T) {\n    if xs.pop() is Some(last) {\n        xs.push(value)\n        xs.push(last)\n    }\n}\nf() {}",
    );
    clean(
        "struct Stack(items [dyn]int)::{\n    grow(&mut this) {\n        this.items.push(this.items[0])\n        this.again()\n    }\n    again(&mut this) {}\n}\nf() {}",
    );
    clean(
        "f() {\n    mut h := make()\n    match &mut h {\n        held => {\n            held.value = 2\n        }\n    }\n    println(h.value)\n}",
    );
}

#[test]
fn a_reference_that_a_call_stores_is_followed() {
    conflicts(
        "f() {\n    mut x := 1\n    mut all := [dyn]&int.()\n    all.push(&x)\n    x = 2\n    println(*all[0])\n}",
    );
}

#[test]
fn a_distinct_parameter_of_a_view_method_borrows_nothing_of_the_view() {
    // each elided lifetime of a parameter is its own (GRAMMAR 3.1), also next to a `distinct` type
    clean(
        "type Text := distinct int\n\
         struct Lens&(n &int)::{\n    read(&mut this, text &Text) => ()\n}\n\
         f(v &mut Lens&) {\n    text := Text.(1)\n    v.read(&text)\n}",
    );
}

#[test]
fn an_alias_in_a_signature_is_read_as_what_it_names() {
    // the elided lifetime of each parameter stays its own (GRAMMAR 3.1) when the result is named by an alias
    clean(
        "type Outcome := Res<none, int>\n\
         struct Lens&(n &int)::{\n    read(&mut this, text &int) Outcome => .Ok(())\n}\n\
         f(v &mut Lens&) {\n    text := 1\n    a := v.read(&text)\n}",
    );
    // and an alias of a reference still says that the result borrows
    conflicts(
        "type Shared := &int\nfirst(n &int) Shared => n\nf() {\n    mut x := 1\n    a := first(&x)\n    x = 2\n    println(*a)\n}",
    );
}

#[test]
fn a_borrow_stored_in_a_loop_is_still_one_after_it() {
    for (held, borrow) in [("&int", "&xs[0]"), ("&mut int", "&mut xs[0]")] {
        let source = format!(
            "f(n int) {{\n    mut xs := [dyn]int.()\n    mut kept := [dyn]{held}.()\n    mut i := 0\n    for i < n {{\n        kept.push({borrow})\n        i += 1\n    }}\n    xs.push(1)\n    println(kept.len())\n}}"
        );
        assert_eq!(
            super::fault_explain::names_of(&source),
            ["BorrowConflict"],
            "{source}"
        );
    }
}

#[test]
fn a_value_of_a_map_that_may_be_changed_borrows_the_map() {
    conflicts(
        "f() {\n    mut map := Map<int, int>.()\n    map.insert(1, 1)\n    held := map.getMut(&1)\n    map.insert(2, 2)\n    println(held is None)\n}",
    );
}

#[test]
fn a_map_that_is_looped_over_is_not_changed() {
    conflicts(
        "f() {\n    mut map := Map<int, int>.()\n    map.insert(1, 1)\n    for key, value in &map {\n        map.insert(*key + 1, *value)\n    }\n}",
    );
}
