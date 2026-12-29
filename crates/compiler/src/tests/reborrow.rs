//! The reborrow coercion of built-in pointers (GRAMMAR 5.15), `.copy` (5.6) and a variant without its `()`
//! payload (5.1).

use typeck::TypeFaultTag;

use super::{interpreter::returns, printing::prints, typeck_bodies::assert_faults};
use interpreter::Value;

#[test]
fn a_reference_to_a_reference_is_a_reference() {
    returns(
        "take(x &int) int => *x\nbump(x &mut int) { *x += 1 }\nf() int {\n    mut n := 1\n    mut r := &mut n\n    bump(&mut r)\n    s := &n\n    t := &s\n    take(&t) + take(t)\n}",
        Value::Int(4),
    );
}

// `*T` has no values yet (`new` is not built), so this is checked only
#[test]
fn a_reference_to_an_owned_pointer_is_one_to_what_it_points_at() {
    assert_faults(
        "take(x &int) {}\nbump(x &mut int) {}\nf(p &*int, q &mut *int) {\n    take(p)\n    take(q)\n    bump(q)\n}",
        &[],
    );
}

// a coercion never decides a generic argument (GRAMMAR 5.15)
#[test]
fn a_generic_argument_is_what_is_written() {
    assert_faults(
        "take<T>(x &T, y T) {}\nf(a &&int, b int) {\n    take(a, b)\n}",
        &[TypeFaultTag::MismatchedTypes],
    );
}

#[test]
fn a_text_behind_two_references_is_a_text() {
    prints(
        "enum Word&(Plain(&str))\nshow(t &str) { println(t) }\nsay(w &Word&) {\n    match w {\n        .Plain(t) => show(t),\n    }\n}\npub main() {\n    say(&Word.Plain(\"hi\"))\n}",
        "hi\n",
    );
}

#[test]
fn copy_makes_an_owned_value() {
    prints(
        "pub main() {\n    text := \"abc\"\n    mut owned := text[1..].copy\n    owned = \"xy\".copy\n    println(owned)\n    t := &text\n    println(t.copy)\n    mut n := 3\n    r := &n\n    m := r.copy\n    n = 4\n    println(m)\n    println(n.copy)\n}",
        "xy\nabc\n3\n4\n",
    );
}

#[test]
fn a_variant_with_no_payload_to_give_is_written_bare() {
    returns(
        "f() int {\n    a := done(true)\n    match a {\n        Ok => 1,\n        Err(_) => 2,\n    }\n}\ndone(yes bool) Res<none, int> {\n    if !yes {\n        return Err(0)\n    }\n    Ok\n}",
        Value::Int(1),
    );
}

#[test]
fn a_bare_variant_needs_a_payload_that_is_none() {
    assert_faults(
        "f() {\n    a ?int := Some\n}",
        &[TypeFaultTag::MissingArgument],
    );
}

#[test]
fn a_float_has_pi() {
    returns(
        "f() bool => f64.PI > 3.14 && f64.PI < 3.15",
        Value::Bool(true),
    );
}

#[test]
fn a_type_has_constants_of_its_own() {
    returns(
        "pub struct S(n int)::{\n    pub const N int => 3\n    twice() int => This.N * 2\n}\nf() int => S.N + S.twice()",
        Value::Int(9),
    );
}
