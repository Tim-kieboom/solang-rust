//! Typing of bodies, end to end: literals, locals and operators (GRAMMAR 4.1, 4.2, 5.15, 5.24). The printout
//! writes the type of every local and, as a suffix, of every number.

use typeck::TypeFaultTag::{self, FloatToInt, LiteralOutOfRange, MismatchedOperands};

use super::typeck_items::typed_bodies;

/// `source` types without faults and its bodies hold every one of `expected`.
fn assert_bodies(source: &str, expected: &[&str]) {
    let (text, tags) = typed_bodies(source);
    assert!(tags.is_empty(), "{tags:?}\n{source}\n{text}");
    for part in expected {
        assert!(text.contains(part), "missing `{part}` in:\n{text}");
    }
}

/// The type faults of `source` are exactly `expected`.
pub(super) fn assert_faults(source: &str, expected: &[TypeFaultTag]) {
    let (text, tags) = typed_bodies(source);
    assert_eq!(tags, expected, "{source}\n{text}");
}

fn assert_not_yet(source: &str) {
    assert_faults(source, &[TypeFaultTag::NotYetSupported]);
}

#[test]
fn a_declaration_has_the_type_of_its_value_or_the_written_one() {
    assert_bodies(
        "f() {\n    var := true\n    var2 int := 1\n    mut var3 := 'f'\n    mut var4 char := 'f'\n    s := \"a\"\n    u := ()\n}",
        &[
            "var bool := true",
            "var2 int := 1int",
            "mut var3 char := 'f'",
            "mut var4 char := 'f'",
            "s &str := \"a\"",
            "u none := ()",
        ],
    );
}

#[test]
fn a_number_without_a_suffix_defaults_to_int_or_f64() {
    assert_bodies(
        "f() {\n    a := 1\n    b := 1.5\n    _ := 2\n}",
        &["a int := 1int", "b f64 := 1.5f64", "_ := 2int"],
    );
}

#[test]
fn a_number_takes_the_type_the_context_expects() {
    assert_bodies(
        "f(big i64) u8 {\n    x u8 := 1 + 2\n    y f32 := 0.5\n    z := big + 1\n    a := 1\n    b i16 := a\n    3\n}",
        &[
            "x u8 := 1u8 + 2u8",
            "y f32 := 0.5f32",
            "z i64 := big + 1i64",
            "a i16 := 1i16",
            "3u8",
        ],
    );
}

#[test]
fn a_suffix_names_the_type() {
    assert_bodies(
        "f() {\n    mask := 0xFF_u8\n    big := 1_000_000u64\n    half := 0.5f32\n    low := -128i8\n}",
        &[
            "mask u8 := 255u8",
            "big u64 := 1000000u64",
            "half f32 := 0.5f32",
            "low i8 := -128i8",
        ],
    );
}

#[test]
fn a_literal_outside_its_type_is_out_of_range() {
    // a number with a suffix is checked by the parser; here the type comes from the context
    assert_faults("f() { x u8 := 300 }", &[LiteralOutOfRange]);
    assert_faults("f() { x i8 := -129 }", &[LiteralOutOfRange]);
    assert_faults("f() u8 => 256", &[LiteralOutOfRange]);
    assert_faults("const C u8 := 300", &[LiteralOutOfRange]);
}

#[test]
fn a_float_is_never_an_integer() {
    assert_faults("f() { x int := 1.5 }", &[FloatToInt]);
    assert_faults("f(a u8) { x := a + 1.5 }", &[FloatToInt]);
}

#[test]
fn operators_on_primitives_give_their_operands_type_or_bool() {
    assert_bodies(
        "f(a int, b int, c &int, d bool) int {\n    total := a + b * 2\n    sum := c + a\n    less := a < b\n    both := d && less || !d\n    negative := -a\n    bits := a << 2 & b\n    total\n}",
        &[
            "total int := a + (b * 2int)",
            "sum int := *c + a",
            "less bool := a < b",
            "both bool := (d && less) || !d",
            "negative int := -a",
            "bits int := (a << 2int) & b",
        ],
    );
}

#[test]
fn an_assignment_checks_the_value_against_the_place() {
    assert_bodies(
        "f() {\n    mut total := 0.0\n    total += 1.5\n    total = 2.0\n}",
        &[
            "mut total f64 := 0.0f64",
            "total += 1.5f64",
            "total = 2.0f64",
        ],
    );
}

#[test]
fn operands_of_two_types_are_mismatched() {
    assert_faults(
        "f(small int, big i64) { x := small + big }",
        &[MismatchedOperands],
    );
    assert_faults("f(a int, b u8) { x := a == b }", &[MismatchedOperands]);
    assert_faults("f() { x := 1 + true }", &[MismatchedOperands]);
    assert_faults(
        "f() {\n    mut x := 1\n    x += 1.5\n}",
        &[MismatchedOperands],
    );
    assert_faults("f() { x := 1 + 2.0 }", &[MismatchedOperands]);
}

#[test]
fn one_fault_does_not_cause_a_second() {
    assert_faults(
        "f(a int, b i64) {\n    x := a + b\n    y := x + 1\n    z u8 := y\n}",
        &[MismatchedOperands],
    );
}

#[test]
fn a_constant_without_a_written_type_has_the_type_of_its_value() {
    assert_bodies("const MAX := 10", &["MAX() 10int"]);
}

#[test]
fn a_value_of_the_wrong_type_is_not_accepted() {
    assert_faults("f() { x int := \"a\" }", &[TypeFaultTag::MismatchedTypes]);
    assert_faults("f() u8 => true", &[TypeFaultTag::MismatchedTypes]);
    assert_faults("f() int {}", &[TypeFaultTag::MismatchedTypes]);
    assert_faults("f(a int) { x bool := a }", &[TypeFaultTag::MismatchedTypes]);
    assert_faults(
        "f() {\n    mut x := 1\n    x = true\n}",
        &[TypeFaultTag::MismatchedTypes],
    );
    assert_faults("f() { x f64 := 1 }", &[TypeFaultTag::MismatchedTypes]);
    assert_not_yet("f() { x := true + false }");
    assert_not_yet("f() { x := !1.5 }");
    assert_not_yet("f(a u8) { x := -a }");
    assert_not_yet("f() { x := 1 && 2 }");
}

#[test]
fn what_the_checker_cannot_type_in_a_body_is_reported_once() {
    assert_not_yet("g() {}\nf() { x := g }");
    assert_not_yet("f() { x [dyn]int := [for i in 3 => i] }");
    assert_not_yet("f() { x := (1, 2) }");
    assert_not_yet("f(a []int) { x := a[0] + 1 }");
}

#[test]
fn an_assignment_to_a_local_without_mut_is_not_accepted() {
    assert_faults(
        "f() {\n    x := 1\n    x = 2\n}",
        &[TypeFaultTag::AssignToImmutable],
    );
    assert_faults(
        "f(a int) {\n    a += 1\n}",
        &[TypeFaultTag::AssignToImmutable],
    );
}

#[test]
fn a_reference_has_the_type_of_what_it_points_at() {
    assert_bodies(
        "f() {\n    mut a := 1\n    r := &a\n    m := &mut a\n    b := *r\n    *m = b\n    *m += 1\n}",
        &[
            "r &int := &a",
            "m &mut int := &mut a",
            "b int := *r",
            "*m = b",
            "*m += 1int",
        ],
    );
}

#[test]
fn an_operand_that_is_a_reference_is_read_through() {
    assert_bodies(
        "f(a &int, mut b &mut u8) {\n    c := a + 1\n    d := -a\n    *b += 1\n}",
        &["c int := *a + 1int", "d int := -*a", "*b += 1u8"],
    );
}

#[test]
fn what_is_not_mutable_is_not_written_through_a_reference() {
    assert_faults(
        "f() {\n    a := 1\n    r := &mut a\n}",
        &[TypeFaultTag::AssignToImmutable],
    );
    assert_faults(
        "f(r &int) {\n    *r = 1\n}",
        &[TypeFaultTag::AssignToImmutable],
    );
    assert_faults(
        "f(r &int) {\n    m := &mut *r\n}",
        &[TypeFaultTag::AssignToImmutable],
    );
}

#[test]
fn only_a_reference_is_dereferenced() {
    assert_not_yet("f(a int) {\n    b := *a\n}");
}

#[test]
fn a_field_of_a_struct_that_is_not_typed_is_not_unknown() {
    // the struct with a bound, and the field of it
    assert_faults(
        "trait Marker {}\nstruct View<T: Marker>&(x &int)::{\n    read(&this) { y := this.x }\n}",
        &[TypeFaultTag::NotYetSupported; 2],
    );
}

#[test]
fn this_in_a_cast_is_the_type_the_function_is_attached_to() {
    // GRAMMAR 2.3: `This` is the type, also in a `&this` method and in a function without `this`
    assert_bodies("i64::from8(x i8) i64 => This.(x)", &["i64.(x)"]);
    assert_bodies(
        "i64::plus(&this, x i8) i64 => *this + This.(x)",
        &["*this + i64.(x)"],
    );
}

#[test]
fn a_value_that_never_ends_is_an_operand_of_any_type() {
    for source in [
        "f() int {\n    x := 1 + { return 2 }\n    x\n}",
        "f() int {\n    x := { return 2 } + 1\n    x\n}",
        "f() int {\n    x := -{ return 2 }\n}",
        "f() int {\n    x := !{ return 2 }\n}",
        "f() int {\n    x := { return 2 } == { return 3 }\n    0\n}",
        "f() int {\n    mut x := 1\n    x += { return 2 }\n    x\n}",
    ] {
        assert_bodies(source, &["return 2"]);
    }
}

#[test]
fn a_borrowed_number_stays_undecided() {
    // GRAMMAR 5.24: a literal takes its type from the context, also after it was borrowed
    assert_bodies(
        "f() {\n    x := 5\n    r := &x\n    y u8 := x\n}",
        &["x u8 := 5u8", "r &u8 := &x"],
    );
    assert_bodies(
        "f() {\n    x := 5\n    r := &x\n    y u8 := *r\n}",
        &["x u8 := 5u8", "r &u8 := &x", "y u8 := *r"],
    );
    assert_bodies(
        "f() {\n    mut x := 5\n    r := &mut x\n    *r = 7u8\n}",
        &["mut x u8 := 5u8", "r &mut u8 := &mut x"],
    );
    assert_bodies(
        "f() {\n    x := 1.5\n    r := &&x\n    y f32 := **r\n}",
        &["x f32 := 1.5f32", "r &&f32 := &&x"],
    );
    assert_bodies(
        "f() {\n    x := 5\n    r := &x\n    match r {\n        1 => 0,\n        _ => 1,\n    }\n    y u8 := x\n}",
        &["x u8 := 5u8"],
    );
}

#[test]
fn what_is_behind_a_reference_is_still_checked() {
    assert_faults(
        "f() {\n    x := 300\n    r := &x\n    y u8 := *r\n}",
        &[LiteralOutOfRange],
    );
    // a shared reference is not written through, whatever it points at turns out to be
    assert_faults(
        "f() {\n    x := 5\n    r := &x\n    *r = 6\n}",
        &[TypeFaultTag::AssignToImmutable],
    );
    assert_faults(
        "f() {\n    x := 5\n    r := &x\n    y u8 := x\n    z i32 := *r\n}",
        &[TypeFaultTag::MismatchedTypes],
    );
}
