//! Drops (GRAMMAR 5.16): a value that is still owned at the end of its scope is dropped, in the reverse order
//! of declaration, and each value is dropped once.

use borrowck::MoveFaultTag;
use faults::Faultable;
use typeck::TypeFaultTag;

use super::{
    printing::{left_over, prints},
    typeck_items::compiled,
};
use crate::CompileFault;

/// `Noisy` says when it is dropped.
const NOISY: &str = "struct Noisy(id int)\nNoisy::impl Drop drop(&mut this) { println(this.id) }\nmake(id int) Noisy => Noisy(id: id)\ntake(value Noisy) {}\nstruct Duo(left Noisy, right Noisy)\n";

#[track_caller]
fn drops(body: &str, expected: &[i64]) {
    let expected: String = expected.iter().map(|line| format!("{line}\n")).collect();
    prints(&format!("{NOISY}{body}"), &expected);
}

#[test]
fn locals_and_parameters_drop_in_reverse_order() {
    drops(
        "pub main() {\n    a := make(1)\n    b := make(2)\n    println(0)\n}",
        &[0, 2, 1],
    );
    drops(
        "f(a Noisy, b Noisy) {\n    println(0)\n}\npub main() {\n    f(make(1), make(2))\n}",
        &[0, 2, 1],
    );
    drops(
        "pub main() {\n    a := make(1)\n    {\n        b := make(2)\n    }\n    println(0)\n}",
        &[2, 0, 1],
    );
}

#[test]
fn a_moved_value_is_dropped_by_where_it_went() {
    drops(
        "pub main() {\n    a := make(1)\n    take(a)\n    println(0)\n}",
        &[1, 0],
    );
    drops(
        "pass(a Noisy) Noisy => a\npub main() {\n    b := pass(make(1))\n    println(0)\n}",
        &[0, 1],
    );
    drops(
        "f() Noisy {\n    a := make(1)\n    b := make(2)\n    return a\n}\npub main() {\n    c := f()\n    println(0)\n}",
        &[2, 0, 1],
    );
}

#[test]
fn a_value_moved_on_one_way_is_dropped_on_the_other() {
    drops(
        "f(c bool) {\n    a := make(1)\n    if c {\n        take(a)\n    }\n    println(0)\n}\npub main() {\n    f(true)\n    f(false)\n}",
        &[1, 0, 0, 1],
    );
    drops(
        "f(c bool) {\n    mut a := make(1)\n    if c {\n        take(a)\n    }\n    a = make(2)\n    println(0)\n}\npub main() {\n    f(true)\n    f(false)\n}",
        &[1, 0, 2, 1, 0, 2],
    );
    drops(
        "f(c bool) {\n    pair := Duo(left: make(1), right: make(2))\n    if c {\n        take(pair.left)\n    }\n    println(0)\n}\npub main() {\n    f(true)\n    f(false)\n}",
        &[1, 0, 2, 0, 1, 2],
    );
}

#[test]
fn an_assignment_drops_the_old_value() {
    drops(
        "pub main() {\n    mut a := make(1)\n    a = make(2)\n    println(0)\n}",
        &[1, 0, 2],
    );
    drops(
        "pub main() {\n    mut a := make(1)\n    take(a)\n    a = make(2)\n    println(0)\n}",
        &[1, 0, 2],
    );
    drops(
        "change(a &mut Noisy) {\n    *a = make(2)\n}\npub main() {\n    mut a := make(1)\n    change(&mut a)\n    println(0)\n}",
        &[1, 0, 2],
    );
}

#[test]
fn a_temporary_drops_at_the_end_of_its_statement() {
    drops(
        "pub main() {\n    make(1)\n    println(0)\n    _ := make(2)\n    println(0)\n    println(make(3).id)\n    println(0)\n}",
        &[1, 0, 2, 0, 3, 3, 0],
    );
    drops(
        "pub main() {\n    a := make(1)\n    _ := a\n    println(0)\n}",
        &[1, 0],
    );
}

#[test]
fn every_way_out_of_a_scope_drops_it() {
    drops(
        "pub main() {\n    mut i := 0\n    for i < 3 {\n        a := make(i)\n        i += 1\n        if i == 1 {\n            continue\n        }\n        println(9)\n        break\n    }\n}",
        &[0, 9, 1],
    );
    drops(
        "fail() Res<int, int> => Err(5)\nf() Res<int, int> {\n    a := make(1)\n    x := fail()?\n    Ok(x)\n}\npub main() {\n    r := f()\n    println(0)\n}",
        &[1, 0],
    );
}

#[test]
fn what_a_value_holds_drops_after_it() {
    drops(
        "struct Owner(first Noisy, second Noisy)\nOwner::impl Drop drop(&mut this) { println(0) }\npub main() {\n    a := Owner(first: make(1), second: make(2))\n}",
        &[0, 1, 2],
    );
    drops(
        "pub main() {\n    a := Duo(left: make(1), right: make(2))\n}",
        &[1, 2],
    );
    drops(
        "pub main() {\n    a := Some(make(1))\n    println(0)\n}",
        &[0, 1],
    );
}

#[test]
fn a_part_that_was_moved_out_is_not_dropped_again() {
    drops(
        "pub main() {\n    a := Duo(left: make(1), right: make(2))\n    take(a.left)\n    println(0)\n}",
        &[1, 0, 2],
    );
    drops(
        "pub main() {\n    a := Some(make(1))\n    if a is Some(held) {\n        println(0)\n    }\n    println(5)\n}",
        &[0, 1, 5],
    );
}

#[test]
fn drop_ends_a_life_early_and_forget_leaks() {
    drops(
        "pub main() {\n    a := make(1)\n    drop(a)\n    println(0)\n    b := make(2)\n    forget(b)\n    println(3)\n}",
        &[1, 0, 3],
    );
}

#[test]
fn a_generic_value_drops_what_it_is() {
    drops(
        "hold<T>(value T) {}\npub main() {\n    hold(make(1))\n    hold(7)\n    println(0)\n}",
        &[1, 0],
    );
}

#[test]
fn what_an_early_exit_returns_is_moved() {
    drops(
        "f(r Res<int, Noisy>) Res<int, Noisy> {\n    x := r?\n    Ok(x)\n}\npub main() {\n    a := f(Err(make(1)))\n    println(0)\n}",
        &[0, 1],
    );
}

#[test]
fn a_struct_update_moves_a_generic_field() {
    drops(
        "struct Held<T>(value T, count int)\npub main() {\n    a := Held(value: make(1), count: 1)\n    b := Held(count: 2, ..a)\n    println(b.count)\n}",
        &[2, 1],
    );
}

fn faults(source: &str) -> Vec<String> {
    let (compiler, _) = compiled(&format!("{NOISY}{source}"));
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Move(fault) => format!("{:?}", fault.kind().tag()),
            CompileFault::Type(fault) => format!("{:?}", fault.kind().tag()),
            other => panic!("{other:?}\n{source}"),
        })
        .collect()
}

#[track_caller]
fn refused(source: &str, expected: impl std::fmt::Debug) {
    assert_eq!(faults(source), [format!("{expected:?}")], "{source}");
}

#[test]
fn a_type_is_not_both_drop_and_auto_clone() {
    refused(
        "struct Both(id int)::{\n    impl AutoClone {}\n    impl Drop drop(&mut this) {}\n}",
        TypeFaultTag::DropAutoClone,
    );
}

#[test]
fn drop_is_not_called_as_a_method() {
    refused(
        "f(mut a Noisy) {\n    a.drop()\n}",
        TypeFaultTag::ExplicitDrop,
    );
}

#[test]
fn nothing_is_moved_out_of_a_drop_type() {
    let conn = "struct Conn(socket Noisy, port int)\nConn::impl Drop drop(&mut this) {}\n";
    refused(
        &format!("{conn}f(c Conn) {{\n    take(c.socket)\n}}"),
        MoveFaultTag::MoveOutOfDrop,
    );
    refused(
        &format!("{conn}f(c Conn) Conn => Conn(port: 1, ..c)"),
        MoveFaultTag::MoveOutOfDrop,
    );
    let clean =
        format!("{conn}f(c Conn) int => c.port\ng(c Conn) Conn => Conn(socket: make(2), ..c)\n");
    assert_eq!(faults(&clean), Vec::<String>::new(), "{clean}");
}

#[test]
fn a_way_that_binds_nothing_still_drops_the_rest_once() {
    drops(
        "f(x ?Noisy) {\n    if x is Some(held) {\n        println(0)\n    }\n    println(5)\n}\npub main() {\n    f(Some(make(1)))\n    f(None)\n}",
        &[0, 1, 5, 5],
    );
}

#[test]
fn a_value_that_a_loop_moves_and_fills_again_drops_once_each_time() {
    drops(
        "pub main() {\n    mut a := make(0)\n    mut i := 0\n    for i < 2 {\n        take(a)\n        i += 1\n        a = make(i)\n    }\n    println(9)\n}",
        &[0, 1, 9, 2],
    );
}

#[test]
fn a_generic_type_and_an_enum_can_be_drop() {
    drops(
        "struct Wrap<T>(value T)\nWrap<T>::impl Drop drop(&mut this) { println(0) }\npub main() {\n    a := Wrap(value: make(1))\n    b := Wrap(value: 2)\n}",
        &[0, 0, 1],
    );
    drops(
        "enum Slot (Full(Noisy), Empty)\nSlot::impl Drop drop(&mut this) { println(0) }\npub main() {\n    a := Slot.Full(make(1))\n    b := Slot.Empty\n}",
        &[0, 0, 1],
    );
}

#[test]
fn a_guard_that_does_not_hold_leaves_the_value_for_the_next_arm() {
    drops(
        "f(n int) {\n    a := Some(make(n))\n    match &a {\n        .Some(held) if held.id > 1 => println(7),\n        _ => println(8),\n    }\n}\npub main() {\n    f(1)\n    f(2)\n}",
        &[8, 1, 7, 2],
    );
}

#[test]
fn an_array_drops_its_elements_in_index_order() {
    drops(
        "pub main() {\n    mut xs := [dyn]Noisy.()\n    xs.push(make(1))\n    xs.push(make(2))\n    println(0)\n}",
        &[0, 1, 2],
    );
    drops(
        "take_all(xs [dyn]Noisy) {}\npub main() {\n    mut xs := [dyn]Noisy.()\n    xs.push(make(1))\n    take_all(xs)\n    println(0)\n}",
        &[1, 0],
    );
}

#[test]
fn what_is_popped_or_replaced_is_dropped_once() {
    drops(
        "pub main() {\n    mut xs := [dyn]Noisy.()\n    xs.push(make(1))\n    xs.push(make(2))\n    if xs.pop() is Some(held) {\n        println(0)\n    }\n    println(5)\n}",
        &[0, 2, 5, 1],
    );
    drops(
        "pub main() {\n    mut xs := [dyn]Noisy.()\n    xs.push(make(1))\n    xs[0] = make(2)\n    println(0)\n}",
        &[1, 0, 2],
    );
}

#[test]
fn an_array_frees_its_memory() {
    // `prints` also checks that a run leaves nothing allocated
    prints(
        "struct Bag(items [dyn]int)\nfill() [dyn]int {\n    mut xs := [dyn]int.()\n    mut i := 0\n    for i < 20 {\n        xs.push(i)\n        i += 1\n    }\n    xs\n}\nearly(stop bool) {\n    xs := fill()\n    if stop {\n        return\n    }\n    println(xs.len())\n}\npub main() {\n    mut rows := [dyn][dyn]int.()\n    rows.push(fill())\n    rows.push(fill())\n    bag := Bag(items: fill())\n    mut xs := fill()\n    xs = fill()\n    early(true)\n    early(false)\n    fill()\n    println([dyn]int.().len())\n}",
        "20\n0\n",
    );
}

#[test]
fn what_is_forgotten_stays_allocated() {
    let left =
        left_over("pub main() {\n    mut xs := [dyn]int.()\n    xs.push(1)\n    forget(xs)\n}");
    assert_eq!((left.allocations, left.bytes), (1, 32));
}

#[test]
fn a_guard_that_does_not_hold_leaves_an_owned_value_for_the_next_arm() {
    drops(
        "f(n int) {\n    match Some(make(n)) {\n        .Some(held) if held.id > 1 => println(7),\n        .Some(other) => println(8),\n        _ => println(9),\n    }\n}\npub main() {\n    f(1)\n    f(2)\n}",
        &[8, 1, 7, 2],
    );
}

#[test]
fn a_guard_that_writes_something_else_may_guard_an_owned_value() {
    drops(
        "check(n &mut int) bool { *n += 1\n true }\nf() {\n    mut count := 0\n    a := Some(make(1))\n    match a {\n        .Some(held) if check(&mut count) => println(held.id + 6),\n        _ => println(9),\n    }\n    println(count)\n}\npub main() {\n    f()\n}",
        &[7, 1, 1],
    );
}

#[test]
fn a_value_moved_by_an_or_pattern_is_dropped_once() {
    drops(
        "enum Pick (A(Noisy), B(Noisy), C)\n\
         f(p Pick) {\n    match p {\n        .A(n) | .B(n) => take(n),\n        .C => {},\n    }\n    println(0)\n}\n\
         pub main() {\n    f(Pick.A(make(1)))\n    f(Pick.B(make(2)))\n    f(Pick.C)\n}",
        &[1, 0, 2, 0, 0],
    );
}

/// Unlike a `Ptr`, a `*T` owns what it points at: what is taken out of it is moved, not copied.
#[test]
fn what_is_taken_out_of_an_owned_pointer_is_moved() {
    let held = "struct Held(socket Noisy, n int)::{\n    take(this) {}\n}\n";
    for body in [
        "f(p *Held) {\n    take(p.socket)\n    take(p.socket)\n}",
        "f(p *Held) {\n    p.take()\n    p.take()\n}",
        "f(p *Held) {\n    take(p.socket)\n    p.take()\n}",
    ] {
        refused(&format!("{held}{body}"), MoveFaultTag::UseAfterMove);
    }
    // the box that is behind a reference does not give anything away
    refused(
        &format!("{held}f(p &*Held) {{\n    take(p.socket)\n}}"),
        MoveFaultTag::MoveOutOfBorrow,
    );
    let clean = format!("{held}f(p *Held) int => p.n\n");
    assert_eq!(faults(&clean), Vec::<String>::new(), "{clean}");
}

#[test]
fn a_value_moved_out_of_a_box_is_dropped_once() {
    drops(
        "pub main() {\n    held := new(make(1))\n    take(*held)\n    println(0)\n}",
        &[1, 0],
    );
    drops(
        "f(c bool) {\n    held := new(make(1))\n    if c {\n        take(*held)\n    }\n    println(0)\n}\npub main() {\n    f(true)\n    f(false)\n}",
        &[1, 0, 0, 1],
    );
    // the other part is still dropped with the box
    drops(
        "pub main() {\n    pair := new(Duo(left: make(1), right: make(2)))\n    take(pair.left)\n    println(0)\n}",
        &[1, 0, 2],
    );
    // and the box takes a new value
    drops(
        "pub main() {\n    mut held := new(make(1))\n    take(*held)\n    *held = make(2)\n    println(0)\n}",
        &[1, 0, 2],
    );
}

#[test]
fn a_box_that_was_moved_out_of_still_gives_its_memory_back() {
    let left = left_over(
        "enum Tree(Leaf(int), Node(*Tree, *Tree))\nsum(tree Tree) int {\n    match tree {\n        .Leaf(n) => n,\n        .Node(left, right) => sum(*left) + sum(*right),\n    }\n}\npub main() {\n    tree := Tree.Node(new(.Leaf(4)), new(.Node(new(.Leaf(5)), new(.Leaf(6)))))\n    println(sum(tree))\n    one := new(1)\n    copied := *one + *one\n    println(copied)\n}",
    );
    assert_eq!((left.allocations, left.bytes), (0, 0));
}

#[test]
fn a_move_out_of_a_box_is_checked_as_other_moves_are() {
    let held = "struct Held(socket Noisy)\nHeld::impl Drop drop(&mut this) {}\nstruct Keeps(boxed *Noisy)\n";
    for (body, expected) in [
        // what has `Drop` is not taken apart, in a box as outside one
        (
            "f(p *Held) {\n    take((*p).socket)\n}",
            MoveFaultTag::MoveOutOfDrop,
        ),
        (
            "f() {\n    p := new(make(1))\n    r := &*p\n    take(*p)\n    println(r.id)\n}",
            MoveFaultTag::MoveWhileBorrowed,
        ),
        (
            "f(k &Keeps) {\n    take(*k.boxed)\n}",
            MoveFaultTag::MoveOutOfBorrow,
        ),
        (
            "f(p *Noisy) {\n    for i < 2 {\n        take(*p)\n    }\n}",
            MoveFaultTag::UseAfterMove,
        ),
    ] {
        let body = body.replace("for i < 2", "mut i := 0\n    i += 1\n    for i < 2");
        refused(&format!("{held}{body}"), expected);
    }
}

#[test]
fn boxes_in_other_values_are_moved_out_of() {
    // a box that is a field
    drops(
        "struct Keeps(boxed *Noisy, other Noisy)\npub main() {\n    k := Keeps(boxed: new(make(1)), other: make(2))\n    take(*k.boxed)\n    println(0)\n}",
        &[1, 0, 2],
    );
    // a box in a box
    drops(
        "pub main() {\n    p := new(new(make(1)))\n    take(**p)\n    println(0)\n}",
        &[1, 0],
    );
    // anew each round of a loop
    drops(
        "pub main() {\n    mut i := 0\n    for i < 2 {\n        p := new(make(i))\n        take(*p)\n        i += 1\n    }\n    println(9)\n}",
        &[0, 1, 9],
    );
}

#[test]
fn a_tree_of_boxes_is_taken_apart_and_built_again() {
    let left = left_over(
        "enum Node<T>(Leaf(T), Pair(*Node<T>, *Node<T>))\nswap(node Node<str>) Node<str> {\n    match node {\n        .Leaf(text) => .Leaf(text),\n        .Pair(left, right) => {\n            first := swap(*right)\n            second := swap(*left)\n            return .Pair(new(first), new(second))\n        },\n    }\n}\nshow(node &Node<str>) {\n    match node {\n        .Leaf(text) => println(text),\n        .Pair(left, right) => {\n            show(left)\n            show(right)\n        },\n    }\n}\npub main() {\n    tree := Node.Pair(new(.Leaf(\"a\".copy)), new(.Leaf(\"b\".copy)))\n    show(&swap(tree))\n}",
    );
    assert_eq!((left.allocations, left.bytes), (0, 0));
}

/// `new(v)` of `std.mem` puts a value on the heap (GRAMMAR 5.32), and the box owns it.
#[test]
fn a_box_frees_its_memory_and_what_it_holds() {
    prints(
        "struct Pair(a int, b int)\nsum(p &Pair) int => p.a + p.b\nenum Tree(Leaf(int), Node(*Tree, *Tree))\ntotal(t &Tree) int => match t {\n    .Leaf(n) => *n,\n    .Node(left, right) => total(left) + total(right),\n}\npub main() {\n    one *int := new(1)\n    pair := new(Pair(a: 2, b: 3))\n    println(pair.a + sum(&pair))\n    tree := Tree.Node(new(.Leaf(4)), new(.Node(new(.Leaf(5)), new(.Leaf(6)))))\n    println(total(&tree))\n    seven := new(Tree.Leaf(7))\n    println(total(&seven))\n}",
        "7\n15\n7\n",
    );
}

#[test]
fn what_a_box_holds_is_dropped_with_it() {
    drops(
        "pub main() {\n    held := new(make(1))\n    println(0)\n}",
        &[0, 1],
    );
    drops(
        "pub main() {\n    mut held := new(make(1))\n    held = new(make(2))\n    println(0)\n}",
        &[1, 0, 2],
    );
}

/// A `[]T` cannot be read yet, so what `toArray()` took is seen where it is dropped.
#[test]
fn what_is_turned_into_an_array_is_dropped_with_it() {
    drops(
        "pub main() {\n    mut xs := [dyn]Noisy.()\n    xs.push(make(1))\n    xs.push(make(2))\n    held := xs.intoIter().toArray()\n    println(0)\n}",
        &[0, 1, 2],
    );
}
