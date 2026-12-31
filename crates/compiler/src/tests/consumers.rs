//! `collect`, `join` and `sum` (PRELUDE 4, "Iterators"): what takes every item of an iterator at once.

use interpreter::Value;

use super::{fault_explain::names_of, interpreter::returns};

const DIGITS: &str = "digits(list &[..]int) int {\n    mut all := 0\n    for it in list { all = all * 10 + *it }\n    all\n}\n";

#[test]
fn what_an_iterator_gives_is_collected() {
    for body in [
        "f() int {\n    source := [dyn]int.[1, 2, 3]\n    list [dyn]int := source.iter().map(Fn{*it}).collect()\n    digits(&list)\n}",
        "gather(source &[..]int) [dyn]int => source.iter().map(Fn{*it}).collect()\nf() int {\n    list := gather(&[dyn]int.[1, 2, 3])\n    digits(&list)\n}",
        "f() int {\n    list [dyn]int := (1..4).collect()\n    digits(&list)\n}",
    ] {
        returns(&format!("{DIGITS}{body}"), Value::Int(123));
    }
}

#[test]
fn what_is_collected_needs_a_type() {
    assert_eq!(
        names_of("f() { list := (1..4).collect() }"),
        ["UntypedGenerator"]
    );
}

#[test]
fn texts_are_joined() {
    for body in [
        "f() int {\n    words := [dyn]&str.[\"ab\", \"c\", \"de\"]\n    joined := words.join(\", \")\n    int.(u8.lossy(joined.len()))\n}",
        "f() int {\n    words := [dyn]&str.[\"ab\", \"c\", \"de\"]\n    joined := words.iter().join(\", \")\n    int.(u8.lossy(joined.len()))\n}",
        "f() int {\n    words := [\"ab\", \"c\", \"de\"]\n    joined := words.iter().map(Fn{*it}).join(\", \")\n    int.(u8.lossy(joined.len()))\n}",
    ] {
        returns(body, Value::Int(9));
    }
}

#[test]
fn numbers_are_summed() {
    for body in [
        "f() int => [dyn]int.[1, 2, 3].iter().sum()",
        "f() int => [1, 2, 3].sum()",
        "f() int => (1..4).sum()",
        "f() int => [dyn]int.[1, 2, 3].iter().map(Fn{*it}).sum()",
    ] {
        returns(body, Value::Int(6));
    }
    returns("f() int => [dyn]int.().iter().sum()", Value::Int(0));
}

#[test]
fn only_what_is_text_is_joined_and_only_numbers_are_summed() {
    assert_eq!(
        names_of("f() { x := [1, 2].iter().join(\", \") }"),
        ["MismatchedTypes"]
    );
    assert_eq!(names_of("f() { x := [true].sum() }"), ["BoundNotMet"]);
}

#[test]
fn a_method_of_the_type_comes_first() {
    returns(
        "struct Basket(n int)\nBasket::sum(&this) int => this.n\nf() int => Basket(n: 7).sum()",
        Value::Int(7),
    );
}

#[test]
fn floats_are_summed_too() {
    returns(
        "f() int => if [1.5, 2.0].sum() == 3.5 { 1 } else { 0 }",
        Value::Int(1),
    );
}

/// `skip(count)` of `std.iter` leaves the first `count` items out.
#[test]
fn the_first_items_are_skipped() {
    returns(
        &format!(
            "{DIGITS}f() int {{\n    source := [dyn]int.[1, 2, 3]\n    list [dyn]int := source.iter().map(Fn{{*it}}).skip(1).collect()\n    digits(&list)\n}}"
        ),
        Value::Int(23),
    );
    for count in [3, 9] {
        returns(
            &format!("f() int => [dyn]int.[1, 2, 3].iter().map(Fn{{*it}}).skip({count}).sum()"),
            Value::Int(0),
        );
    }
}

/// `toDynArray()` names the type of what is collected, so nothing else has to.
#[test]
fn an_iterator_is_turned_into_an_array() {
    for body in [
        "f() int {\n    list := (1..4).toDynArray()\n    digits(&list)\n}",
        "f() int {\n    source := [dyn]int.[1, 2, 3]\n    list := source.iter().map(Fn{*it}).toDynArray()\n    digits(&list)\n}",
    ] {
        returns(&format!("{DIGITS}{body}"), Value::Int(123));
    }
}
