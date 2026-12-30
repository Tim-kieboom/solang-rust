//! Lifetimes (GRAMMAR 3.1): `'a` in references, slices, view types, bounds and `&'a this`, never in `<..>`.

use super::file::{assert_fault, faults_of, ok};
use crate::FaultTag;

fn function(source: &str) -> String {
    ok(source)
}

#[test]
fn references_name_their_lifetime() {
    assert_eq!(
        function("longest(a &'a str, b &'a str) &'a str => a"),
        "longest(a &'a str, b &'a str) &'a str {\n    a\n}"
    );
    assert_eq!(
        function("f(a &'a mut int, b &'_ int) {}"),
        "f(a &'a mut int, b &'_ int) none {}"
    );
    assert_eq!(
        function("name() &'static str => \"sol\""),
        "name() &'static str {\n    \"sol\"\n}"
    );
}

#[test]
fn a_type_parameter_may_be_bounded_by_a_lifetime() {
    assert_eq!(
        function("wrap<T: 'static>(v T) T => v"),
        "wrap<T: 'static>(v T) T {\n    v\n}"
    );
    assert_eq!(
        function("f<T: Display + 'a>(v &'a T) {}"),
        "f<T: Display + 'a>(v &'a T) none {}"
    );
}

#[test]
fn a_view_type_names_its_lifetimes_after_the_ampersand() {
    assert_eq!(
        function("f(e Entry<int>&'a, p Pair&['a, 'b], q Parser&) {}"),
        "f(e Entry<int>&'a, p Pair&['a, 'b], q Parser&) none {}"
    );
    assert_eq!(
        ok("Entry<T>&['a]::{\n    peek(&'a this) &'a T => todo()\n}"),
        "Entry<T>&'a::peek(&'a this) &'a T {\n    todo()\n}"
    );
}

#[test]
fn slices_name_their_lifetime() {
    assert_eq!(
        function("f(a [&'a]u8, b [&'a mut]u8) {}"),
        "f(a [&'a]u8, b [&'a mut]u8) none {}"
    );
}

#[test]
fn a_method_receiver_names_its_lifetime() {
    assert_eq!(
        function("Data::get(&'a this) &'a int => 1"),
        "Data::get(&'a this) &'a int {\n    1\n}"
    );
    assert_eq!(
        function("Data::edit(&'a mut this) {}"),
        "Data::edit(&'a mut this) none {}"
    );
}

#[test]
fn a_struct_declares_the_lifetimes_its_fields_use() {
    assert_eq!(
        ok("struct View&['a](data [&'a]u8, bytes [&'a mut]u8)"),
        "struct View&['a](\n    data [&'a]u8,\n    bytes [&'a mut]u8,\n)"
    );
}

#[test]
fn a_char_is_not_a_lifetime() {
    assert_eq!(
        function("f(x &'a int) => '_'"),
        "f(x &'a int) none {\n    '_'\n}"
    );
    assert_eq!(function("f() => 'a'"), "f() none {\n    'a'\n}");
}

#[test]
fn lifetimes_are_never_in_angle_brackets() {
    for source in [
        // the `err` lines of GRAMMAR 3.1
        "f<'a>(a &'a int) &'a int => a",
        "struct Pair<'a, 'b>(a &'a int, b &'b int)",
        "struct Cursor<'b>&(a &int, b &'b int)",
        "f<T, 'a>(a &'a T) => a",
        "f<'static>(a int) => a",
        // and the same in every other place that has `<..>`
        "Entry<'a, T>::{ peek(&this) {} }",
        "f(p Parser<'a>) {}",
        "trait Visitor<'de> {}",
        "type Text<'a> := &'a str",
    ] {
        assert_fault(source, FaultTag::LifetimeInGenerics);
    }
}

#[test]
fn static_cannot_be_declared() {
    assert_fault(
        "struct View&['static](a &int)",
        FaultTag::StaticLifetimeDeclared,
    );
}

#[test]
fn static_and_anonymous_lifetimes_parse_without_a_declaration() {
    assert!(faults_of("f(a &'static int, b &'_ int) {}").is_empty());
}

#[test]
fn a_lifetime_needs_something_to_name() {
    assert_fault("f(a &'a) {}", FaultTag::ExpectedType);
    assert_fault("f(a ['a]u8) {}", FaultTag::ExpectedArrayLength);
}

#[test]
fn a_where_clause_says_which_lifetime_outlives_which() {
    assert_eq!(
        function("pick(a &'a int, b &'b int) &'a int where 'b: 'a => b"),
        "pick(a &'a int, b &'b int) &'a int where 'b: 'a {\n    b\n}"
    );
}

#[test]
fn a_name_used_as_a_namespace_has_no_marker() {
    assert_fault(
        "f(src &str) { words := Words&.make(src) }",
        FaultTag::ViewMarkerOnName,
    );
    // a cast target is a type, and a spaced `&` is the operator
    ok("f(x Token) { y := Token&.(x) }");
    ok("f(flags Mode) { both := flags & .Read }");
}

#[test]
fn a_method_block_bounds_what_its_head_declares() {
    assert_eq!(
        ok("Map<K, V>::where K: PartialEq {\n    len(&this) uint => 0\n}"),
        "Map<K, V>::where K: PartialEq len(&this) uint {\n    0\n}"
    );
    assert_fault(
        "Map<K, V>::where T: PartialEq {}",
        FaultTag::UnknownGenericParameter,
    );
}

#[test]
fn a_method_block_has_constants() {
    assert_eq!(
        ok("S::{\n    pub const N u8 => 3\n}"),
        "pub S::const N u8 => 3"
    );
}

#[test]
fn const_parameters_and_generics_in_front_of_a_head() {
    assert_eq!(
        ok("count<const N uint>(xs &[N]int) uint => 0"),
        "count<const N uint>(xs &[N]int) uint {\n    0\n}"
    );
    ok("<T: Debug, const N uint> [N]T::impl Debug {}");
    ok("<T> [..]T::{ a(&this) {} }");
    // who may write it is judged later (`ForeignInherent`), but a block of this kind holds no constants
    assert_fault(
        "<T> [dyn]T::{ const N u8 => 1 }",
        FaultTag::ExpectedExactToken,
    );
}
