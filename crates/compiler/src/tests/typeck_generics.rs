//! Generic functions and structs without bounds (GRAMMAR 3, 5.2, 5.18), end to end: the body is checked once
//! against the parameters, and a use names its type arguments or has them inferred.

use typeck::TypeFaultTag::{self, MissingArgument};

use super::typeck_items::typed_bodies;

fn assert_bodies(source: &str, expected: &[&str]) {
    let (text, tags) = typed_bodies(source);
    assert!(tags.is_empty(), "{tags:?}\n{source}\n{text}");
    for part in expected {
        assert!(text.contains(part), "missing `{part}` in:\n{text}");
    }
}

fn assert_faults(source: &str, expected: &[TypeFaultTag]) {
    let (text, tags) = typed_bodies(source);
    assert_eq!(tags, expected, "{source}\n{text}");
}

fn assert_not_yet(source: &str) {
    assert_faults(source, &[TypeFaultTag::NotYetSupported]);
}

#[test]
fn type_arguments_are_inferred_from_the_arguments() {
    assert_bodies(
        "same<T>(x T) T => x\nf() {\n    a := same(1u8)\n    b := same(true)\n    c := same(1)\n}",
        &[
            "a u8 := same<u8>(x: 1u8)",
            "b bool := same<bool>(x: true)",
            "c int := same<int>(x: 1int)",
        ],
    );
}

#[test]
fn type_arguments_are_inferred_from_what_is_expected() {
    assert_bodies(
        "same<T>(x T) T => x\nf() {\n    a u8 := same(1)\n}",
        &["a u8 := same<u8>(x: 1u8)"],
    );
}

#[test]
fn type_arguments_are_written() {
    assert_bodies(
        "pair<A, B>(a A, b B) A => a\nf() {\n    x := pair<u8, i32>(1, 2)\n}",
        &["x u8 := pair<u8, i32>(a: 1u8, b: 2i32)"],
    );
}

#[test]
fn a_parameter_is_found_inside_other_types() {
    assert_bodies(
        "read<T>(x &T) T => *x\nf() {\n    n := 5\n    y u8 := read(&n)\n}",
        &["n u8 := 5u8", "y u8 := read<u8>(x: &n)"],
    );
}

#[test]
fn a_generic_body_is_checked_once_against_its_parameters() {
    assert_bodies(
        "first<A, B>(a A, b B) A {\n    x := a\n    y := &b\n    x\n}",
        &["x A := a", "y &B := &b"],
    );
    // nothing says what `T` can do, and two parameters are two types
    assert_not_yet("add<T>(a T, b T) T => a + b");
    assert_faults(
        "wrong<A, B>(a A, b B) A => b",
        &[TypeFaultTag::MismatchedTypes],
    );
    assert_faults("one<T>() T => 1", &[TypeFaultTag::MismatchedTypes]);
}

#[test]
fn a_type_argument_that_nothing_decides_is_reported() {
    assert_faults(
        "make<T>() {}\nf() {\n    make()\n}",
        &[TypeFaultTag::CannotInfer],
    );
    assert_bodies("make<T>() {}\nf() {\n    make<u8>()\n}", &["make<u8>()"]);
}

#[test]
fn the_number_of_type_arguments_is_checked() {
    assert_faults(
        "same<T>(x T) T => x\nf() {\n    x := same<u8, u8>(1)\n}",
        &[TypeFaultTag::TypeArgumentCount],
    );
    assert_faults(
        "struct Pair<T>(left T)\nf(a Pair) {}",
        &[TypeFaultTag::TypeArgumentCount],
    );
    assert_faults(
        "struct Point(x int)\nf(a Point<int>) {}",
        &[TypeFaultTag::TypeArgumentCount],
    );
}

#[test]
fn a_generic_struct_has_its_arguments_in_its_type() {
    assert_bodies(
        "struct Pair<A, B>(left A, right B)\nf() {\n    p := Pair(left: 1u8, right: true)\n    l := p.left\n    r := p.right\n}",
        &["p Pair<u8, bool> :=", "l u8 := p.left", "r bool := p.right"],
    );
    assert_bodies(
        "struct Wrap<T>(value T)\nf() {\n    w := Wrap<u8>(value: 1)\n    v := w.value\n}",
        &["w Wrap<u8> :=", "v u8 := w.value"],
    );
    assert_bodies(
        "struct Wrap<T>(value T)\nf(w &Wrap<i32>) i32 => w.value\ng() {\n    n := f(&Wrap(value: 1))\n}",
        &["n i32 :="],
    );
    assert_faults(
        "struct Wrap<T>(value T)\nf() {\n    w := Wrap<u8>()\n}",
        &[MissingArgument],
    );
}

#[test]
fn a_generic_struct_has_methods() {
    assert_bodies(
        "struct Wrap<T>(value T)::{\n    get(&this) T => this.value\n}\nf() {\n    w := Wrap(value: 1u8)\n    v := w.get()\n}",
        &["v u8 := (&w).get<u8>()"],
    );
    assert_bodies(
        "struct Wrap<T>(value T)\nWrap<T>::of(value T) Wrap<T> => Wrap(value: value)\nf() {\n    a := Wrap.of(1u8)\n}",
        &["a Wrap<u8> :="],
    );
}

#[test]
fn a_parameter_is_sized_unless_it_says_otherwise() {
    assert_not_yet("take<T>(x &T) {}\nf(s &[..]u8) {\n    take(s)\n}");
    assert_bodies(
        "take<T: ?Sized>(x &T) {}\nf(s &[..]u8) {\n    take(s)\n}",
        &["take<[..]u8>(x: s)"],
    );
}

#[test]
fn a_bound_is_not_typed_yet() {
    assert_not_yet("f<T: Into<u8>>(x T) {}");
}

#[test]
fn a_mistake_in_a_borrowed_argument_is_one_fault() {
    super::enums::assert_faults(
        "g<T: Display>(v &T) none => ()\nf(a int) { g(&(a + true)) }",
        &[typeck::TypeFaultTag::MismatchedOperands],
    );
    // also when the mistake is where the value was made
    super::enums::assert_faults(
        "g<T: Display>(v &T) none => ()\nf(a int) {\n    x := a + true\n    g(&x)\n}",
        &[typeck::TypeFaultTag::MismatchedOperands],
    );
}

#[test]
fn a_type_parameter_that_nothing_decides_takes_its_default() {
    // O180: before the number's own default, so the `3` beside a `uint` is one
    let same = "same<L, R = L>(a L, b R) {}\n";
    for body in [
        "f(a uint) { same(a, 3) }",
        "f(a u8) { x := 3\n same(a, x)\n y u8 := x }",
        "f(a uint) { same(3, a) }",
        "f() { same(1.5, 2.0) }",
    ] {
        assert_faults(&format!("{same}{body}"), &[]);
    }
    assert_faults(
        &format!("{same}f(a u8) {{ same(a, 300) }}"),
        &[TypeFaultTag::LiteralOutOfRange],
    );
    assert_faults(
        &format!("{same}f(a str) {{ same(a, 3) }}"),
        &[TypeFaultTag::MismatchedTypes],
    );
    // what is written or given decides it first
    assert_faults(&format!("{same}f(a str, b uint) {{ same(a, b) }}"), &[]);
}
