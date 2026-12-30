//! The methods of a `[dyn]T` that take what an element is asked (docs/TODO.md, "Closures and iterator adaptors" step 6), which follow
//! Rust's names (PRELUDE 4).

use interpreter::Value;

use super::{fault_explain::names_of, interpreter::returns};

#[test]
fn an_array_says_whether_it_holds_a_value() {
    returns(
        "f() int {\n    list := [dyn]int.[3, 1, 2]\n    wanted := 1\n    absent := 7\n    if list.contains(&wanted) && !list.contains(&absent) { 1 } else { 0 }\n}",
        Value::Int(1),
    );
}

#[test]
fn a_partition_point_is_where_the_closure_stops_holding() {
    returns(
        "f() int {\n    list := [dyn]int.[1, 3, 5, 7]\n    limit_ := 5\n    int.(u8.lossy(list.partitionPoint(Fn{*it < limit_})))\n}",
        Value::Int(2),
    );
    returns(
        "f() int {\n    list := [dyn]int.[]\n    int.(u8.lossy(list.partitionPoint(Fn{*it < 1})))\n}",
        Value::Int(0),
    );
}

#[test]
fn an_array_is_sorted_in_place() {
    returns(
        "f() int {\n    mut list := [dyn]int.[4, 2, 5, 1, 3]\n    list.sort()\n    list[0] * 10000 + list[1] * 1000 + list[2] * 100 + list[3] * 10 + list[4]\n}",
        Value::Int(12345),
    );
}

#[test]
fn sorting_by_a_closure_keeps_the_order_of_equals() {
    // by the tens only: 21 stays before 20, and 12 before 11
    returns(
        "import std.cmp.Ordering\n\
         f() int {\n    mut list := [dyn]int.[21, 12, 20, 11]\n    \
         list.sortBy(Fn{a, b => {\n        x := *a / 10\n        y := *b / 10\n        \
         if x < y { Ordering.Less } else if x > y { Ordering.Greater } else { Ordering.Equal }\n    }})\n    \
         list[0] * 1000000 + list[1] * 10000 + list[2] * 100 + list[3]\n}",
        Value::Int(12112120),
    );
}

#[test]
fn the_windows_of_an_array_are_its_neighbours() {
    returns(
        "f() int {\n    list := [dyn]int.[1, 2, 4, 8]\n    list.windows(2).fold(0, Fn{sum, w => sum * 100 + w[1] - w[0]})\n}",
        Value::Int(10204),
    );
}

#[test]
fn sorting_moves_what_owns_something_and_drops_each_once() {
    returns(
        "import std.cmp.Ordering\n\
         f() int {\n    mut dropped := 0\n    {\n        mut list := [dyn][dyn]int.[[dyn]int.[3], [dyn]int.[1], [dyn]int.[2]]\n        \
         list.sortBy(Fn{a, b => if a[0] < b[0] { Ordering.Less } else { Ordering.Greater }})\n        \
         dropped = list[0][0] * 100 + list[1][0] * 10 + list[2][0]\n    }\n    dropped\n}",
        Value::Int(123),
    );
}

#[test]
fn every_array_has_the_methods_of_a_slice() {
    for body in [
        "f() int {\n    list := [3, 1, 2]\n    if list.contains(&2) { 1 } else { 0 }\n}",
        "has(list &[..]int) bool => list.contains(&2)\nf() int {\n    list := [dyn]int.[1, 2]\n    if has(&list) { 1 } else { 0 }\n}",
        "f() int {\n    list := [dyn]int.[1, 2]\n    part := &list[0..2]\n    if part.contains(&2) { 1 } else { 0 }\n}",
    ] {
        returns(body, Value::Int(1));
    }
}

#[test]
fn a_slice_and_a_fixed_array_are_sorted_in_place() {
    for body in [
        "f() int {\n    mut list := [4, 2, 5, 1, 3]\n    list.sort()\n    \
         list[0] * 10000 + list[1] * 1000 + list[2] * 100 + list[3] * 10 + list[4]\n}",
        "order(list &mut [..]int) { list.sort() }\nf() int {\n    mut list := [dyn]int.[4, 2, 5, 1, 3]\n    order(&mut list)\n    \
         list[0] * 10000 + list[1] * 1000 + list[2] * 100 + list[3] * 10 + list[4]\n}",
    ] {
        returns(body, Value::Int(12345));
    }
}

#[test]
fn the_ends_of_an_array_are_read() {
    returns(
        "number(value ?&int) int => match value {\n    Some(it) => *it\n    None => 0\n}\n\
         f() int {\n    list := [7, 8, 9]\n    \
         number(list.first()) * 1000 + number(list.last()) * 100 + number(list.get(1)) * 10 + number(list.get(3))\n}",
        Value::Int(7980),
    );
}

#[test]
fn a_method_block_in_front_of_which_stand_generics_is_that_of_std() {
    assert_eq!(
        names_of("<T> [..]T::{ twice(&this) uint => this.len() * 2 }"),
        ["ForeignInherent"]
    );
}

#[test]
fn no_method_block_is_headed_by_a_bare_parameter() {
    assert_eq!(
        names_of("<T> T::{ me(&this) bool => true }"),
        ["BlanketInherent"]
    );
}
