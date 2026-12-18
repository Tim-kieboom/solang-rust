//! Reserved words (GRAMMAR 1): keywords and primitive type names cannot be names.

use super::file::{assert_fault, ok};

#[test]
fn the_async_keywords_are_reserved_now() {
    for word in ["task", "spawn", "async", "await"] {
        assert_fault(&format!("f() {{ {word} := 1 }}"), "ReservedKeyword");
    }
}

#[test]
fn a_reserved_word_is_no_function_parameter_or_field_name() {
    assert_fault("f(await int) {}", "ReservedKeyword");
    assert_fault("struct S(task int)", "ReservedKeyword");
    assert_fault("f() { a.spawn }", "ReservedKeyword");
}

#[test]
fn the_other_new_keywords_cannot_be_names_either() {
    for word in ["is", "type", "distinct", "impl", "dyn", "unsafe", "undefined", "extern", "new"] {
        assert_fault(&format!("f() {{ {word} := 1 }}"), "ReservedKeyword");
    }
}

#[test]
fn a_primitive_type_name_cannot_be_a_variable_parameter_or_field() {
    for word in ["uint", "u8", "u128", "i128", "never", "none", "f32"] {
        assert_fault(&format!("f() {{ {word} := 1 }}"), "ReservedTypeName");
        assert_fault(&format!("f({word} int) {{}}"), "ReservedTypeName");
        assert_fault(&format!("struct S({word} int)"), "ReservedTypeName");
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
