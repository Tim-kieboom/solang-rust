//! The methods of a `[dyn]T` that take what an element is asked (docs/TODO.md, "Closures and iterator adaptors" step 6), which follow
//! Rust's names (PRELUDE 4).

use interpreter::Value;

use super::interpreter::returns;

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
