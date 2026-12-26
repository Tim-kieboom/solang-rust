//! Lowering of item signatures, end to end. The sources follow the `ok` lines of GRAMMAR section 2.

use lowering::LowerFaultTag;

use super::lower::{assert_faults, lowered};

/// `source` lowers without faults and the printout holds every one of `expected`.
fn assert_prints(source: &str, expected: &[&str]) {
    let (text, tags) = lowered(source);
    assert!(tags.is_empty(), "{tags:?}\n{source}\n{text}");
    for part in expected {
        assert!(text.contains(part), "missing `{part}` in:\n{text}");
    }
}

#[test]
fn a_struct_keeps_its_fields_with_visibility_and_default() {
    assert_prints(
        "struct Data(\n    text int,\n    mut(crate) value int = 1,\n    pub condition bool = true,\n)",
        &["struct Data(text int, mut(crate) value int = 1, pub condition bool = true)"],
    );
}

#[test]
fn a_generic_struct_and_its_method_block_see_the_type_parameter() {
    assert_prints(
        "struct Stack<T>(top T)::{\n    peek(&this) T => this.top\n    swap<U>(mut this, other U) U => other\n}",
        &[
            "struct Stack<T>(top T)",
            "Stack<T>::peek(&this) T => {",
            "Stack<T>::swap<U>(mut this, other U) U => {",
        ],
    );
}

#[test]
fn a_method_block_for_a_type_head_declares_its_generics() {
    assert_prints(
        "struct Entry<T>(value T)\nEntry<T>::{\n    orInsert(this, default T) T => default\n}",
        &["Entry<T>::orInsert(this, default T) T => {"],
    );
}

#[test]
fn an_enum_keeps_its_payloads_and_values() {
    assert_prints(
        "enum Shape (Empty, Circle(int), Rect(w int, h int))\nenum Color as u8 (Red = 1, Green, Blue = 4)",
        &[
            "enum Shape (\n    Empty,\n    Circle(int),\n    Rect(w int, h int),\n)",
            "enum Color as u8 (\n    Red = 1,\n    Green,\n    Blue = 4,\n)",
        ],
    );
}

#[test]
fn an_enum_is_generic_over_its_payload() {
    assert_prints(
        "enum Maybe<T> (Some(T), None)",
        &["enum Maybe<T> (\n    Some(T),"],
    );
}

#[test]
fn a_type_declaration_keeps_distinct_and_limit() {
    assert_prints(
        "type Id := uint\npub type Meters := distinct f64\ntype Percent := u8 limit 0..=100",
        &[
            "type Id := uint",
            "pub type Meters := distinct f64",
            "type Percent := u8 limit 0..=100",
        ],
    );
}

#[test]
fn a_global_is_a_const_with_its_value() {
    assert_prints(
        "const GLOBAL := 1\nconst LIMIT u8 := 10\npub const MAX u8 := 10",
        &[
            "const GLOBAL := 1",
            "const LIMIT u8 := 10",
            "pub const MAX u8 := 10",
        ],
    );
}

#[test]
fn a_trait_lists_its_supertraits_and_methods() {
    assert_prints(
        "trait Named {}\ntrait Shape: Named {\n    area(&this) int\n    twice(&this) int => 2\n}",
        &[
            "trait Shape: Named {",
            "area(&this) int\n",
            "twice(&this) int => {",
        ],
    );
}

#[test]
fn a_method_of_a_generic_trait_sees_its_parameter_and_this() {
    assert_prints(
        "trait Convert<T> {\n    into(this) T\n    same(this) This\n}",
        &["trait Convert<T> {", "into(this) T", "same(this) This"],
    );
}

#[test]
fn an_impl_lowers_its_associated_types_and_methods() {
    assert_prints(
        "struct Data(value int)\ntrait Show {\n    show(&this) int\n}\nData::impl Show {\n    type Output := int\n    show(&this) int => this.value\n}",
        &[
            "Data::impl Show {",
            "type Output := int",
            "show(&this) int => {",
        ],
    );
}

#[test]
fn a_generic_impl_sees_the_parameters_of_its_head_and_its_own() {
    assert_prints(
        "struct Wrapper<T>(value T)\ntrait From<E> {}\nWrapper<T>::impl<E> From<E> {\n    keep(this, e E) T => this.value\n}",
        &["Wrapper<T>::impl<E> From<E> {", "keep(this, e E) T => {"],
    );
}

#[test]
fn a_stacked_impl_lists_its_traits() {
    assert_prints(
        "trait A {}\ntrait B {}\nstruct Data(v int)\nData::impl(A, B) {}",
        &["Data::impl(A, B) {}"],
    );
}

#[test]
fn an_unknown_type_in_a_signature_is_a_fault() {
    assert_faults("struct Data(value Missing)", &[LowerFaultTag::UnknownName]);
    assert_faults("enum E (V(Missing))", &[LowerFaultTag::UnknownName]);
    assert_faults("type A := Missing", &[LowerFaultTag::UnknownName]);
}

#[test]
fn a_type_parameter_is_not_in_scope_outside_its_item() {
    assert_faults(
        "struct Stack<T>(top T)\nstruct Other(value T)",
        &[LowerFaultTag::UnknownName],
    );
}

#[test]
fn a_type_of_this_keeps_the_rest_of_its_path_for_typeck() {
    assert_prints(
        "trait Source {\n    next(&mut this) ?This.Item\n}",
        &["next(&mut this) ?This.Item"],
    );
}

#[test]
fn a_computed_array_length_is_printed_with_its_expression() {
    assert_prints("const N uint := 2\nstruct S(buf [N * 2]u8)", &["[N * 2]u8"]);
}
