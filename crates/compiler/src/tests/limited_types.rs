//! Limited types, `type Name := T limit range` (GRAMMAR 2.10, "Limited types").

use interpreter::Value;
use typeck::TypeFaultTag::{
    self, EmptyLimit, LimitNeedsInteger, LimitOperator, LiteralOutOfRange, MismatchedTypes,
};

use super::{enums::assert_faults, interpreter::returns};

const PERCENT: &str = "type Percent := u8 limit 0..=100\ntype Other := u8 limit 0..=100\n";

#[track_caller]
fn gives(declarations: &str, body: &str, expected: i64) {
    returns(
        &format!("{PERCENT}{declarations}\nf() int {{\n{body}\n}}"),
        Value::Int(expected.into()),
    );
}

#[test]
fn try_from_gives_a_value_only_inside_the_range() {
    let read = "read(n u8) int => match Percent.tryFrom(n) {\n    .Some(p) => int.(u8.(p)),\n    .None => -1,\n}";
    gives(
        read,
        "    read(0) * 1_000_000 + read(100) * 1_000 + read(101)",
        99_999,
    );
    gives(
        "type NonZero := u8 limit 1..\nread(n u8) int => match NonZero.tryFrom(n) {\n    .Some(p) => int.(u8.(p)),\n    .None => -1,\n}",
        "    read(0) * 1000 + read(255)",
        -745,
    );
    gives(
        "const LOW i16 := -5\ntype Offset := i16 limit LOW..5\nread(n i16) int => match Offset.tryFrom(n) {\n    .Some(p) => int.(i16.(p)),\n    .None => 100,\n}",
        "    read(-5) * 1_000_000 + read(5) * 1000 + read(-6)",
        -4_899_900,
    );
}

#[test]
fn the_base_cast_takes_the_value_out_and_widens_it() {
    gives(
        "read() ?int {\n    p := Percent.tryFrom(40)?\n    Some(int.(p) + int.(u8.(p)))\n}",
        "    match read() {\n        .Some(n) => n,\n        .None => 0,\n    }",
        80,
    );
}

#[test]
fn limits_of_the_same_range_are_one_type_and_are_compared() {
    gives(
        "same(a Percent, b Other) int => if a == b { 1 } else if a < b { 2 } else { 3 }",
        "    match Percent.tryFrom(1) {\n        .Some(a) => match Other.tryFrom(2) {\n            .Some(b) => same(a, b) * 100 + same(b, a) * 10 + same(a, a),\n            .None => 0,\n        },\n        .None => 0,\n    }",
        231,
    );
}

#[test]
fn a_distinct_limited_type_is_made_by_its_own_try_from() {
    gives(
        "type Small := u8 limit 1..=5\ntype Level := distinct u8 limit 1..=5",
        "    match Level.tryFrom(3) {\n        .Some(level) => int.(u8.(Small.(level))),\n        .None => 0,\n    }",
        3,
    );
}

#[track_caller]
fn refuses(source: &str, tag: TypeFaultTag) {
    assert_faults(&format!("{PERCENT}{source}"), &[tag]);
}

#[test]
fn nothing_but_try_from_makes_a_limited_value() {
    refuses("f() {\n    p Percent := 50\n}", MismatchedTypes);
    refuses("f(x u8) {\n    p := Percent.(x)\n}", MismatchedTypes);
}

#[test]
fn there_is_no_arithmetic_on_a_limited_type() {
    refuses("f(q Percent) {\n    r := q + 1\n}", LimitOperator);
    refuses("f(q Percent) {\n    r := -q\n}", LimitOperator);
    refuses("f(q Percent) {\n    r := q * q\n}", LimitOperator);
}

#[test]
fn a_limit_is_a_range_of_integers_that_is_not_empty() {
    assert_faults("type Half := f64 limit 0.0..=0.5", &[LimitNeedsInteger]);
    assert_faults("type Bad := u8 limit 9..=1", &[EmptyLimit]);
    assert_faults("type Bad := u8 limit 3..3", &[EmptyLimit]);
    assert_faults("type Bad := u8 limit 0..=300", &[LiteralOutOfRange]);
}
