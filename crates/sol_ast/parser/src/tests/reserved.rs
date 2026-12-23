//! Reserved words (GRAMMAR 1): keywords and primitive type names cannot be names.

use super::file::{assert_fault, ok};
use crate::FaultTag;

#[test]
fn a_reserved_word_is_no_function_parameter_or_field_name() {
    assert_fault("f(await int) {}", FaultTag::ReservedKeyword);
    assert_fault("struct S(task int)", FaultTag::ReservedKeyword);
    assert_fault("f() { a.spawn }", FaultTag::ReservedKeyword);
}

#[test]
fn a_primitive_type_name_cannot_be_a_variable_parameter_or_field() {
    for word in ["uint", "u8", "u128", "i128", "never", "none", "f32"] {
        assert_fault(
            &format!("f() {{ {word} := 1 }}"),
            FaultTag::ReservedTypeName,
        );
        assert_fault(&format!("f({word} int) {{}}"), FaultTag::ReservedTypeName);
        assert_fault(&format!("struct S({word} int)"), FaultTag::ReservedTypeName);
    }
}

#[test]
fn the_wide_primitives_are_types() {
    assert_eq!(
        ok("f(a u128, b i128) never {}"),
        "f(a u128, b i128) never {}"
    );
}

#[test]
fn str_is_an_ordinary_name() {
    assert_eq!(ok("f(str int) {}"), "f(str int) none {}");
}
