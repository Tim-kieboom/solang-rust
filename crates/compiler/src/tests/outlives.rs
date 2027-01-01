//! A reference does not outlive what it refers to (GRAMMAR 3.1, 5.31): inside a body, through calls by their
//! signatures, through view types and `T: 'a`, and by the anchor of a reference made from a pointer.

use borrowck::MoveFaultTag::{self, BorrowConflict, BorrowOutlivesValue, LifetimeMismatch};
use faults::Faultable;

use super::typeck_items::compiled;
use crate::CompileFault;

const HELD: &str = "import std.ptr.{Ptr, PtrMut}\nstruct Held(value int)\nstruct View&(held &Held, owned Held)\nid(x &int) &int => x\nfirst(a &'a int, b &int) &'a int => a\nlongest(a &int, b &int) &int => a\nput(v &mut View&'a, h &'a Held) { v.held = h }\nkeep<T: 'static>(v T) T => v\nforever(x &'static int) {}\npass<T>(value T) T => value\n";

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
fn outlives(body: &str) {
    assert_eq!(faults(body), [BorrowOutlivesValue], "{body}");
}

#[track_caller]
fn mismatch(body: &str) {
    assert_eq!(faults(body), [LifetimeMismatch], "{body}");
}

#[test]
fn a_reference_to_a_local_is_not_returned() {
    outlives("f() &'static int {\n    x := 1\n    &x\n}");
    outlives("f(o &int) &int {\n    x := 1\n    &x\n}");
    outlives("f(o &int) &int {\n    x := 1\n    r := &x\n    return r\n}");
    outlives("f(h Held, o &int) &int => &h.value");
    outlives("f(xs [dyn]int, o &int) &int => &xs[0]");
    outlives(
        "f(o &Held) View& {\n    x := Held(value: 1)\n    View(held: &x, owned: Held(value: 2))\n}",
    );
    clean("f(h &Held) &int => &h.value");
    clean("f(xs &[dyn]int) &int => &xs[0]");
    clean("f(h &Held) View& => View(held: h, owned: Held(value: 2))");
    clean("f() &'static str => \"sol\"");
}

#[test]
fn a_local_does_not_end_while_it_is_referred_to() {
    outlives(
        "f(o &int) {\n    mut r := o\n    if true {\n        x := 1\n        r = &x\n    }\n    println(*r)\n}",
    );
    outlives(
        "f(o &int) {\n    mut r := o\n    mut i := 0\n    for i < 3 {\n        println(*r)\n        x := i\n        r = &x\n        i += 1\n    }\n}",
    );
    clean(
        "f(o &int) {\n    mut r := o\n    if true {\n        x := 1\n        r = &x\n        println(*r)\n    }\n}",
    );
}

#[test]
fn a_result_borrows_what_the_signature_says() {
    outlives("f(o &int) &int {\n    x := 1\n    id(&x)\n}");
    outlives("f(o &int) &int {\n    x := 1\n    longest(o, &x)\n}");
    clean("f(o &int) &int {\n    x := 1\n    first(o, &x)\n}");
    clean("f(o &int) &int => id(longest(o, o))");
    outlives("f(o &int) &int {\n    x := 1\n    pass(&x)\n}");
    clean("f(o &int) &int => pass(o)");
    clean("f(o &int) {\n    mut x := 1\n    r := first(o, &x)\n    x = 2\n    println(*r)\n}");
}

#[test]
fn a_parameter_is_returned_only_where_its_lifetime_allows() {
    mismatch("f(a &'a int, b &int) &'a int => b");
    mismatch("f(a &'a int, b &'b int, c &'b int) &'a int => b");
    mismatch("struct One(n int)::{\n    get(&this, other &int) &int => other\n}");
    clean("pick(a &'a int, b &'b int) &'a int where 'b: 'a => b");
    clean("f(a &'a int, b &'a int) &'a int => b");
    clean("f(a &int, b &int) &int => b");
    clean("f(a &'a &int) &'a int => *a");
    clean("f(a &int) &int => &*a");
}

#[test]
fn what_a_view_holds_outlives_the_borrow_of_it() {
    clean("View::{\n    heldOf(&this) &'This Held => this.held\n}");
    clean("View::{\n    heldOf(&this) &Held => this.held\n}");
    clean("View::{\n    ownedOf(&this) &Held => &this.owned\n}");
    mismatch("View::{\n    ownedOf(&this) &'This Held => &this.owned\n}");
    // the result borrows what the view holds, not the view
    clean(
        "View::{\n    heldOf(&this) &'This Held => this.held\n}\nf(h &Held) &Held {\n    v := View(held: h, owned: Held(value: 2))\n    v.heldOf()\n}",
    );
    outlives(
        "View::{\n    ownedOf(&this) &Held => &this.owned\n}\nf(h &Held) &Held {\n    v := View(held: h, owned: Held(value: 2))\n    v.ownedOf()\n}",
    );
}

#[test]
fn what_is_put_behind_a_mutable_reference_lives_long_enough() {
    outlives("f(v &mut View&) {\n    x := Held(value: 1)\n    v.held = &x\n}");
    outlives("f(v &mut View&) {\n    x := Held(value: 1)\n    put(v, &x)\n}");
    mismatch("f(v &mut View&, h &Held) { v.held = h }");
    clean("f(v &mut View&'a, h &'a Held) { v.held = h }");
}

#[test]
fn a_bound_on_a_lifetime_is_kept() {
    outlives("f() {\n    x := 1\n    _ := keep(&x)\n}");
    outlives("f() {\n    x := 1\n    forever(&x)\n}");
    mismatch("f(x &int) { forever(x) }");
    clean("f(x &'static int) {\n    forever(keep(x))\n}");
}

#[test]
fn a_reference_from_a_pointer_borrows_its_anchor() {
    clean("f(x &int) &int => unsafe { Ptr.from(x).asRefIn(x) }");
    clean("f(p Ptr<int>) &'static int => unsafe { p.asStatic() }");
    outlives("f(o &int) &int {\n    x := 1\n    unsafe { Ptr.from(&x).asRefIn(&x) }\n}");
    mismatch("f(a &'a int, b &int) &'a int => unsafe { Ptr.from(a).asRefIn(b) }");
    assert_eq!(
        faults(
            "f() {\n    mut x := 1\n    r := unsafe { PtrMut.from(&mut x).asMutIn(&mut x) }\n    y := &x\n    println(*r + *y)\n}"
        ),
        [BorrowConflict]
    );
}

#[test]
fn a_lifetime_of_the_declaration_ties_a_trailing_block_to_the_value() {
    let pair = "struct Pair&['a, 'b](x &'a int, y &'b int)::{\n    make(x &'a int, y &'b int) This => This(x:, y:)\n    first(&this) &'a int => this.x\n}\n";
    outlives(&format!(
        "{pair}f(o &int) Pair& {{\n    n := 1\n    Pair.make(&n, o)\n}}"
    ));
    outlives(&format!(
        "{pair}f(o &int) &int {{\n    n := 1\n    p := Pair.make(&n, o)\n    p.first()\n}}"
    ));
    clean(&format!("{pair}f(o &int) Pair& => Pair.make(o, o)"));
    clean(&format!(
        "{pair}f(o &int) &int {{\n    p := Pair.make(o, o)\n    p.first()\n}}"
    ));
}

/// What a `*T` points at ends with it, unlike what a reference refers to.
#[test]
fn nothing_borrowed_from_an_owned_pointer_outlives_it() {
    let boxed = "f(o &int) &int {\n    p := new(Held(value: 1))\n";
    outlives(&format!("{boxed}    &p.value\n}}"));
    outlives(&format!("{boxed}    pass(&p.value)\n}}"));
    outlives(&format!("{boxed}    r := id(&p.value)\n    r\n}}"));
    outlives("f(p *Held, o &int) &int => &p.value");
    outlives(
        "f(o &int) {\n    mut r := o\n    if true {\n        p := new(Held(value: 1))\n        r = &p.value\n    }\n    println(*r)\n}",
    );
    clean("f(p &*Held) &int => &p.value");
    clean("f(p &*Held) &int => id(&p.value)");
    clean("f(p *View&) &int => &p.held.value");
    clean("f(o &int) {\n    p := new(Held(value: 1))\n    r := &p.value\n    println(*r)\n}");
}

/// A view type with two lifetimes, whose borrows are told apart.
const TWO: &str = "struct Two&['a, 'b](left &'a int, right &'b int)::{\n    make(left &'a int, right &'b int) This => This(left:, right:)\n    one(&this) &'a int => this.left\n    other(&mut this) &'b int => this.right\n}\n";

#[test]
fn a_result_of_one_lifetime_of_a_type_does_not_borrow_the_other() {
    clean(&format!(
        "{TWO}f(outer &int) &int {{\n    local := 1\n    mut two := Two.make(&local, outer)\n    two.other()\n}}"
    ));
    clean(&format!(
        "{TWO}f(outer &int) &int {{\n    local := 1\n    two := Two.make(outer, &local)\n    moved := two\n    moved.one()\n}}"
    ));
    outlives(&format!(
        "{TWO}f(outer &int) &int {{\n    local := 1\n    mut two := Two.make(&local, outer)\n    two.one()\n}}"
    ));
    outlives(&format!(
        "{TWO}f(outer &int) &int {{\n    local := 1\n    mut two := Two.make(outer, &local)\n    two.other()\n}}"
    ));
}

#[test]
fn what_is_written_into_a_value_with_two_lifetimes_is_borrowed_by_both() {
    outlives(&format!(
        "{TWO}f(outer &int) &int {{\n    local := 1\n    mut two := Two.make(outer, outer)\n    two.right = &local\n    two.other()\n}}"
    ));
}

/// A view with plain data beside its reference, and a result that could hold a reference but is not given one.
const CURSOR: &str = "struct Cursor&(data &Held, position uint, count Count)\nstruct Count(value uint)::impl AutoClone {}\nenum Lost(At(&'static str, uint), Of(&'static str, Count), Nowhere)\n";

#[test]
fn plain_data_copied_out_of_a_view_borrows_nothing() {
    clean(&format!(
        "{CURSOR}lost(c &mut Cursor&) Lost => .At(\"name\", c.position)"
    ));
    clean(&format!(
        "{CURSOR}lost(c &Cursor&) Lost => .Of(\"name\", c.count)"
    ));
    clean(&format!(
        "{CURSOR}lost(c &mut Cursor&) Lost {{\n    at := c.position\n    return .At(\"name\", at)\n}}"
    ));
    mismatch(&format!(
        "{CURSOR}held(c &mut Cursor&) &'static Held => c.data"
    ));
}
