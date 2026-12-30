//! Typing of `return`, calls, struct literals, fields and methods (GRAMMAR 2.3, 4.3, 5.2, 5.3, 5.7, 5.36,
//! 5.38). A call prints every argument with the parameter it goes to, and the adjustments of a receiver (`&`,
//! `*`) are written out.

use typeck::TypeFaultTag::{
    self, AssignToImmutable, AssignToPrivateField, DuplicateArgument, FloatToInt, MismatchedTypes,
    MissingArgument, NotYetSupported, PrivateFieldUpdate, PrivateItem, StructPositionalArg,
    UnexpectedArgument, UnknownArgument, UnknownItem, UnsafeCall, UpdateFromReference,
    UpdateNotLast,
};

use super::typeck_items::{typed_bodies, typed_crate};

const POINT: &str = "struct Point(x int, y int = 0)\n\
    Point::{\n    \
        read(&this) int => this.x\n    \
        set(&mut this, x int) { this.x = x }\n    \
        take(mut this) Point => this\n    \
        origin() Point => Point(x: 0, y: 0)\n\
    }\n";

/// `source` types without faults and its bodies hold every one of `expected`.
fn assert_bodies(source: &str, expected: &[&str]) {
    let (text, tags) = typed_bodies(source);
    assert!(tags.is_empty(), "{tags:?}\n{source}\n{text}");
    for part in expected {
        assert!(text.contains(part), "missing `{part}` in:\n{text}");
    }
}

/// The type faults of `source` are exactly `expected`.
fn assert_faults(source: &str, expected: &[TypeFaultTag]) {
    let (text, tags) = typed_bodies(source);
    assert_eq!(tags, expected, "{source}\n{text}");
}

/// [`assert_faults`] for a source that uses the struct [`POINT`].
fn assert_point_faults(source: &str, expected: &[TypeFaultTag]) {
    assert_faults(&format!("{POINT}{source}"), expected);
}

#[test]
fn a_return_gives_the_value_of_the_function() {
    assert_bodies(
        "add(a int, b int) int { return a + b }\none() u8 { return 1 }\nquit() { return }",
        &["return a + b", "return 1u8", "return\n"],
    );
}

#[test]
fn a_return_has_the_type_of_the_function() {
    assert_faults("f() int { return 1.5 }", &[FloatToInt]);
    assert_faults("f() int { return true }", &[MismatchedTypes]);
}

#[test]
fn a_call_has_the_result_of_the_function_and_its_arguments_the_parameter_types() {
    assert_bodies(
        "add(a u8, b u8) u8 => a + b\nf() {\n    x := add(1, 2)\n    y := add(1, b: 2)\n    z := add(b: 2, a: 1)\n}",
        &[
            "x u8 := add(a: 1u8, b: 2u8)",
            "y u8 := add(a: 1u8, b: 2u8)",
            "z u8 := add(b: 2u8, a: 1u8)",
        ],
    );
}

#[test]
fn a_named_argument_may_be_the_variable_of_the_same_name() {
    assert_bodies(
        "add(a int, b int) int => a + b\nf(a int, b int) int => add(a:, b:)",
        &["add(a: a, b: b)"],
    );
}

#[test]
fn a_parameter_with_a_default_may_be_left_out() {
    assert_bodies(
        "scale(v int, by int = 2, plus int = 0) int => v * by + plus\nf() {\n    a := scale(1)\n    b := scale(1, plus: 3)\n}",
        &[
            "a int := scale(v: 1int)",
            "b int := scale(v: 1int, plus: 3int)",
        ],
    );
}

#[test]
fn a_parameter_without_a_default_is_a_missing_argument() {
    assert_faults("f(a int, b int) {}\ng() { f(1) }", &[MissingArgument]);
    assert_faults(
        "f(a int, b int = 1) {}\ng() { f(b: 2) }",
        &[MissingArgument],
    );
}

#[test]
fn an_argument_that_goes_nowhere_is_a_fault() {
    assert_faults("f(a int) {}\ng() { f(1, 2) }", &[UnexpectedArgument]);
    assert_faults("f(a int) {}\ng() { f(a: 1, b: 2) }", &[UnknownArgument]);
    assert_faults("f(a int) {}\ng() { f(1, a: 2) }", &[DuplicateArgument]);
}

#[test]
fn a_field_is_given_once() {
    assert_faults(
        "struct Point(x u8)\nf() { p := Point(x: 1, x: 2) }",
        &[TypeFaultTag::DuplicateArgument],
    );
}

#[test]
fn an_argument_has_the_type_of_its_parameter() {
    assert_faults("f(a int) {}\ng() { f(1.5) }", &[FloatToInt]);
    assert_faults("f(a int) {}\ng() { f(true) }", &[MismatchedTypes]);
}

#[test]
fn a_function_of_std_can_be_called() {
    assert_bodies(
        "f(x int) {\n    assert(x > 0)\n}",
        &["assert(condition: x > 0int)"],
    );
}

#[test]
fn the_value_of_the_last_call_is_that_of_the_function() {
    // GRAMMAR 4.3: a `;` drops it
    assert_faults("id<T>(x T) T => x\nf() { id(1) }", &[MismatchedTypes]);
    assert_faults("id<T>(x T) T => x\nf() { id(1); }", &[]);
    assert_faults("f() { print(\"a\") }", &[]);
}

#[test]
fn a_call_that_never_returns_ends_its_block() {
    assert_bodies("f() int {\n    unreachable()\n}", &["unreachable<&str>()"]);
}

#[test]
fn a_struct_is_built_with_named_fields() {
    assert_bodies(
        "struct Point(x int, y f64)\nf(x int) {\n    p := Point(x:, y: 2.0)\n    q := Point(y: 1.0, x: 2)\n}",
        &[
            "p Point := Point(x: x, y: 2.0f64)",
            "q Point := Point(y: 1.0f64, x: 2int)",
        ],
    );
}

#[test]
fn a_struct_takes_named_arguments_only() {
    assert_faults(
        "struct Data(a int, b int)\nf() { _ := Data(1, b: 2) }",
        &[StructPositionalArg],
    );
}

#[test]
fn every_field_of_a_struct_literal_is_given_or_filled() {
    assert_faults(
        "struct Data(a int, b int = 1)\nf() { _ := Data(a: 1) }",
        &[MissingArgument],
    );
    assert_bodies(
        "struct Data(a int, b int = 1)\nf() {\n    d := Data(a: 1, ..)\n    e := Data(..d)\n}",
        &["d Data := Data(a: 1int, ..)", "e Data := Data(..d)"],
    );
    assert_faults(
        "struct Data(a int, b int = 1)\nf() { _ := Data(..) }",
        &[MissingArgument],
    );
}

#[test]
fn an_update_is_last_and_is_not_a_reference() {
    assert_faults(
        "struct Data(a int = 0, b int = 0)\nf(d Data) { _ := Data(..d, a: 1) }",
        &[UpdateNotLast],
    );
    assert_faults(
        "struct Data(a int)\nf(d &Data) { _ := Data(..d) }",
        &[UpdateFromReference],
    );
}

#[test]
fn an_unknown_field_of_a_struct_literal_is_unknown() {
    assert_faults(
        "struct Data(a int)\nf() { _ := Data(a: 1, b: 2) }",
        &[UnknownItem],
    );
}

#[test]
fn a_field_has_its_type_also_through_a_reference() {
    assert_bodies(
        "struct Point(x u8)\nf(p Point, r &Point) {\n    a := p.x\n    b := r.x\n}",
        &["a u8 := p.x", "b u8 := (*r).x"],
    );
    assert_faults("struct Point(x u8)\nf(p Point) { p.z }", &[UnknownItem]);
    assert_faults("f(a int) { a.z }", &[UnknownItem]);
}

#[test]
fn a_field_of_a_mutable_place_can_be_assigned() {
    assert_bodies(
        "struct Point(x u8)\nf(mut p Point, r &mut Point) {\n    p.x = 1\n    r.x = 2\n    p.x += 1\n}",
        &["p.x = 1u8", "(*r).x = 2u8", "p.x += 1u8"],
    );
    assert_faults(
        "struct Point(x u8)\nf(p Point) { p.x = 1 }",
        &[AssignToImmutable],
    );
    assert_faults(
        "struct Point(x u8)\nf(mut p &Point) { p.x = 1 }",
        &[AssignToImmutable],
    );
}

#[test]
fn a_method_takes_its_receiver_as_it_says() {
    assert_bodies(
        &format!(
            "{POINT}f(mut p Point, r &Point, m &mut Point) {{\n    a := p.read()\n    p.set(1)\n    b := r.read()\n    c := m.read()\n    m.set(2)\n    d := p.take()\n}}"
        ),
        &[
            "a int := (&p).read()",
            "(&mut p).set(x: 1int)",
            "b int := (&*r).read()",
            "c int := (&*m).read()",
            "(&mut *m).set(x: 2int)",
            "d Point := p.take()",
        ],
    );
}

#[test]
fn a_method_body_reads_and_writes_the_fields_of_this() {
    assert_bodies(
        POINT,
        &["(*this).x\n", "(*this).x = x", "take() {\n    this\n"],
    );
}

#[test]
fn an_associated_function_is_called_on_the_type() {
    assert_bodies(
        &format!("{POINT}f() {{ p := Point.origin() }}"),
        &["p Point := Point.origin()"],
    );
    assert_point_faults("f() { Point.nothing() }", &[UnknownItem]);
}

#[test]
fn an_unknown_method_is_unknown() {
    assert_point_faults("f(p Point) { p.nothing() }", &[UnknownItem]);
}

#[test]
fn a_method_that_changes_its_receiver_needs_a_mutable_one() {
    assert_point_faults("f(p Point) { p.set(1) }", &[AssignToImmutable]);
    assert_point_faults("f(p &Point) { p.set(1) }", &[AssignToImmutable]);
}

/// GRAMMAR 5.26: an unsuffixed number counts as defaulted at the call.
#[test]
fn a_number_is_an_int_when_a_method_is_called_on_it() {
    assert_bodies(
        "int::twice(this) int => this * 2\nf() {\n    a := 1\n    b := a.twice()\n}",
        &["a int := 1int", "b int := a.twice()"],
    );
}

#[test]
fn a_method_is_found_on_a_distinct_type_and_through_an_alias() {
    assert_bodies(
        "struct Data(v int)\ntype Alias := Data\ntype Meters := distinct f64\n\
         Alias::read(&this) int => this.v\nMeters::same(this) Meters => this\n\
         f(d Data, m Meters) {\n    a := d.read()\n    b := m.same()\n}",
        &["a int := (&d).read()", "b Meters := m.same()"],
    );
}

#[test]
fn this_as_a_type_is_the_receiver_in_a_body() {
    assert_bodies(
        "struct Data(v int)\nData::copied(&this) This {\n    d This := Data(v: this.v)\n    d\n}",
        &["d Data := Data(v: (*this).v)"],
    );
}

#[test]
fn what_another_package_hides_cannot_be_used() {
    let shapes = "pub struct Point(pub x int, y int = 0, pub mut(crate) z int = 0)\n\
                  Point::hidden(&this) int => 0\n\
                  pub make() Point => Point(x: 0, ..)\n";
    let check = |body: &str, expected: &[TypeFaultTag]| {
        let main = format!("import crate.shapes.{{Point, make}}\n{body}\n");
        let (text, tags) = typed_crate(&[
            (super::root_file(&main), &main),
            ("<crate>/src/shapes/shapes.sol", shapes),
        ]);
        assert_eq!(tags, expected, "{body}\n{text}");
    };

    check("f() { a := make().x }", &[]);
    check("f() { a := make().y }", &[PrivateItem]);
    check("f() { a := make().hidden() }", &[PrivateItem]);
    check("f(mut p Point) { p.x = 1 }", &[AssignToPrivateField]);
    check("f(mut p Point) { p.z = 1 }", &[]);
    check("f() { _ := Point(x: 1, y: 2, z: 3) }", &[PrivateItem]);
    check(
        "f(p Point) { _ := Point(x: 1, ..p) }",
        &[PrivateFieldUpdate],
    );
}

#[test]
fn this_can_be_called_like_the_type_it_is() {
    assert_bodies(
        "struct Data(v int)\nData::make() Data => This(v: 1)\nData::again() Data => This.make()",
        &["Data(v: 1int)", "Data.make()"],
    );
}

#[test]
fn a_method_and_an_associated_function_are_called_their_own_way() {
    assert_point_faults("f(p Point) { Point.read(p) }", &[NotYetSupported]);
    assert_point_faults("f(p Point) { p.origin() }", &[NotYetSupported]);
}

#[test]
fn a_foreign_signature_holds_what_c_has() {
    // GRAMMAR 5.21: the primitives are C-compatible, `str` and the arrays that own memory are not
    assert_bodies(
        "extern \"C\" (\n    take(a i32, b u64, c f32, d bool)\n)\nf() {\n    take(1, 2, 3.0, true)\n}",
        &["take(a: 1i32, b: 2u64, c: 3.0f32, d: true)"],
    );
    assert_faults("extern \"C\" ( take(a &str) )", &[TypeFaultTag::NotFfiSafe]);
    assert_faults("extern \"C\" ( make() str )", &[TypeFaultTag::NotFfiSafe]);
    assert_faults(
        "extern \"C\" ( make() [dyn]u8 )",
        &[TypeFaultTag::NotFfiSafe],
    );
}

#[test]
fn a_call_of_an_unsafe_foreign_function_needs_unsafe() {
    assert_faults(
        "extern \"C\" ( unsafe stop() )\nf() { stop() }",
        &[UnsafeCall],
    );
}

#[test]
fn int_uint_and_char_are_no_c_types() {
    // the `err` lines of GRAMMAR 5.21
    assert_faults(
        "extern \"C\" ( abs(x int) int )",
        &[TypeFaultTag::NotCType; 2],
    );
    assert_faults("extern \"C\" ( put(x uint) )", &[TypeFaultTag::NotCType]);
    assert_faults(
        "extern \"C\" ( putchar(c char) )",
        &[TypeFaultTag::NotCType],
    );
}

#[test]
fn a_c_type_takes_literals_and_compares() {
    assert_bodies(
        "import std.ffi.{CInt, CSize, CChar}\nextern \"C\" (\n    abs(x CInt) CInt\n    take(a CSize, b CChar)\n)\nf() {\n    x := abs(-3)\n    less := x < 4\n    same := x == abs(3)\n    take(5, 65)\n}",
        &["less bool := x < ", "same bool := x == "],
    );
}

#[test]
fn a_c_type_has_no_arithmetic_and_is_no_primitive() {
    // GRAMMAR 5.21: `a + b` on two `CInt` is a missing impl, an `i32` is never a `CInt`; the first has no
    // name yet
    assert_faults(
        "import std.ffi.CInt\nf(a CInt, b CInt) { c := a + b }",
        &[NotYetSupported],
    );
    assert_faults(
        "import std.ffi.CInt\nf(a i32) CInt => a",
        &[MismatchedTypes],
    );
}

#[test]
fn a_literal_of_a_c_type_fits_it_on_every_target() {
    // `long` is 32 bit on some targets, `char` is signed on some
    assert_faults(
        "import std.ffi.CLong\nf() { x CLong := 3000000000 }",
        &[TypeFaultTag::LiteralOutOfRange],
    );
    assert_faults(
        "import std.ffi.CChar\nf() { x CChar := 200 }",
        &[TypeFaultTag::LiteralOutOfRange],
    );
    assert_faults(
        "import std.ffi.CUInt\nf() { x CUInt := -1 }",
        &[TypeFaultTag::LiteralOutOfRange],
    );
    assert_bodies(
        "import std.ffi.CLong\nf() { x CLong := -2147483648 }",
        &["x CLong := "],
    );
}

#[test]
fn a_lossless_cast_is_typed() {
    // the `ok` lines of GRAMMAR 5.21
    assert_bodies(
        "import std.ffi.{CInt, CSize}\nextern \"C\" (\n    size() CSize\n    cAbs(x CInt) CInt\n)\nf(small i16) {\n    n := uint.(size())\n    r := cAbs(CInt.(small))\n}",
        &["n uint := uint.(size())", "r CInt := cAbs(x: CInt.(small))"],
    );
    assert_bodies(
        "f(n i32, r &u8) {\n    a := i64.(n)\n    b := f64.(n)\n    c := u32.(r)\n}",
        &["a i64 := i64.(n)", "b f64 := f64.(n)", "c u32 := u32.("],
    );
}

#[test]
fn a_literal_in_a_cast_takes_its_type() {
    assert_bodies(
        "import std.ffi.CInt\nf() {\n    a := CInt.(-1)\n    b := u8.(255)\n}",
        &["a CInt := CInt.(-1)", "b u8 := u8.(255u8)"],
    );
    assert_faults("f() { a := u8.(300) }", &[TypeFaultTag::LiteralOutOfRange]);
}

#[test]
fn a_cast_that_can_lose_is_a_fault() {
    assert_faults("f(n int) { a := u8.(n) }", &[TypeFaultTag::LossyCast]);
    assert_faults("f(n f64) { a := i64.(n) }", &[TypeFaultTag::LossyCast]);
    assert_faults("f() { a := i64.(1.5) }", &[TypeFaultTag::LossyCast]);
    // on every target, also where `long` is as wide as an `i64`
    assert_faults(
        "import std.ffi.CLong\nf(big i64) { a := CLong.(big) }",
        &[TypeFaultTag::LossyCast],
    );
    assert_faults(
        "import std.ffi.CChar\nf(a u8) { b := CChar.(a) }",
        &[TypeFaultTag::LossyCast],
    );
    // a local is typed before its cast is judged
    assert_faults(
        "f() {\n    x := 5\n    a := u8.(x)\n}",
        &[TypeFaultTag::LossyCast],
    );
}

#[test]
fn a_cast_the_grammar_does_not_list_is_not_typed() {
    for source in [
        "import std.ffi.CInt\nf(a CInt) { b := f64.(a) }",
        "import std.ffi.{CInt, CLong}\nf(a CInt) { b := CLong.(a) }",
        "f(a bool) { b := int.(a) }",
        "f() { b := int.() }",
    ] {
        assert_faults(source, &[NotYetSupported]);
    }
}

#[test]
fn a_pointer_and_the_bytes_of_a_text_are_typed() {
    // GRAMMAR 2.10 and 5.31: the casts that println needs
    assert_bodies(
        "import std.ptr.Ptr\nf(text &str) {\n    p := Ptr<u8>.(text)\n    b := [..]u8.(text)\n    c := <&[..]u8>.(text)\n    n := b.len()\n}",
        &[
            "p Ptr<u8> := Ptr<u8>.(text)",
            "b &[..]u8 := <&[..]u8>.(text)",
            "c &[..]u8 := <&[..]u8>.(text)",
            "n uint := b.len()",
        ],
    );
    assert_bodies("f(a [&]u8) uint => a.len()", &["a.len()"]);
}

#[test]
fn a_pointer_goes_to_a_foreign_function() {
    // GRAMMAR 5.21: `std.ffi` re-exports `Ptr`
    assert_bodies(
        "import std.ffi.{Ptr, CSize}\nextern \"C\" ( take(data Ptr<u8>, length CSize) )\nf() {\n    take(Ptr<u8>.(\"ab\"), CSize.([..]u8.(\"ab\").len()))\n}",
        &["take(data: Ptr<u8>.("],
    );
}

#[test]
fn a_pointer_points_at_any_type() {
    // GRAMMAR 5.31: `Ptr<T>` is the prelude's generic type
    assert_bodies(
        "import std.ptr.Ptr\nf(a Ptr<i32>, b Ptr<Ptr<u8>>) {\n    x := a\n    y := b\n}",
        &["x Ptr<i32> := a", "y Ptr<Ptr<u8>> := b"],
    );
    assert_faults(
        "import std.ptr.Ptr\nf(a Ptr<i32>) { b Ptr<u8> := a }",
        &[MismatchedTypes],
    );
}

#[test]
fn a_distinct_type_takes_type_parameters() {
    assert_bodies(
        "type Id<T> := distinct uint\nf(a Id<int>) { b := a }",
        &["b Id<int> := a"],
    );
}

#[test]
fn what_is_not_built_of_pointers_and_slices_is_not_typed() {
    for source in [
        "import std.ptr.Ptr\nf() { p := Ptr<u8>.(5) }",
        // only `Ptr<u8>` is made from a text (GRAMMAR 5.31)
        "import std.ptr.Ptr\nf() { p := Ptr<i64>.(\"ab\") }",
        "f() { b := [..]u8.(5) }",
    ] {
        assert_faults(source, &[NotYetSupported]);
    }
    // only an array type has `len()` (GRAMMAR 2.4)
    assert_faults("f(a int) { n := a.len() }", &[TypeFaultTag::UnknownItem]);
}

#[test]
fn the_two_ways_to_write_a_slice_reference_are_one_type() {
    // GRAMMAR 3.3
    assert_bodies(
        "f(a [&]u8, b &[..]u8, c [&mut]int, d &mut [..]int) {\n    x [&]u8 := b\n    y &[..]u8 := a\n    z [&mut]int := d\n    w &mut [..]int := c\n}",
        &[
            "x &[..]u8 := b",
            "y &[..]u8 := a",
            "z &mut [..]int := d",
            "w &mut [..]int := c",
        ],
    );
}

// `message impl Display = ""`: left out, the default says what the type is
#[test]
fn a_literal_default_decides_the_type_of_its_parameter() {
    super::printing::prints(
        "show(message impl Display = \"none\") => println(message)\npub main() {\n    show()\n    show(5)\n}",
        "none\n5\n",
    );
    super::const_statements::gives("f() => todo()", &[]);
}
