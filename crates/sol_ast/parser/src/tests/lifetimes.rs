//! Lifetimes (GRAMMAR 3.1): `'a` in references, slices, generic lists, generic arguments and `&'a this`.

use super::file::{assert_fault, faults_of, ok};

fn function(source: &str) -> String {
    ok(source)
}

#[test]
fn references_name_their_lifetime() {
    assert_eq!(
        function("longest<'a>(a &'a str, b &'a str) &'a str => a"),
        "longest<'a>(a &'a str, b &'a str) &'a str {\n    a\n}"
    );
    assert_eq!(
        function("f<'a>(a &'a mut int, b &'_ int) {}"),
        "f<'a>(a &'a mut int, b &'_ int) none {}"
    );
    assert_eq!(function("name() &'static str => \"sol\""), "name() &'static str {\n    \"sol\"\n}");
}

#[test]
fn a_lifetime_may_outlive_another() {
    assert_eq!(
        function("pick<'a, 'b: 'a>(a &'a int, b &'b int) &'a int => b"),
        "pick<'a, 'b: 'a>(a &'a int, b &'b int) &'a int {\n    b\n}"
    );
    assert_eq!(function("f<'a, 'b, 'c: 'a + 'b>() {}"), "f<'a, 'b, 'c: 'a + 'b>() none {}");
}

#[test]
fn a_type_parameter_may_be_bounded_by_a_lifetime() {
    assert_eq!(function("wrap<T: 'static>(v T) T => v"), "wrap<T: 'static>(v T) T {\n    v\n}");
    assert_eq!(
        function("f<'a, T: Display + 'a>(v &'a T) {}"),
        "f<'a, T: Display + 'a>(v &'a T) none {}"
    );
}

#[test]
fn generic_arguments_start_with_lifetimes() {
    assert_eq!(
        function("f<'a>(e Entry<'a, int>, g Entry<'_, int>) {}"),
        "f<'a>(e Entry<'a, int>, g Entry<'_, int>) none {}"
    );
    assert_eq!(function("f<'a>(p Parser<'a>) {}"), "f<'a>(p Parser<'a>) none {}");
}

#[test]
fn slices_name_their_lifetime() {
    assert_eq!(
        function("f<'a>(a [&'a]u8, b [&'a mut]u8) {}"),
        "f<'a>(a [&'a]u8, b [&'a mut]u8) none {}"
    );
}

#[test]
fn a_method_receiver_names_its_lifetime() {
    assert_eq!(
        function("Data::get<'a>(&'a this) &'a int => 1"),
        "Data::get<'a>(&'a this) &'a int {\n    1\n}"
    );
    assert_eq!(
        function("Data::edit<'a>(&'a mut this) {}"),
        "Data::edit<'a>(&'a mut this) none {}"
    );
}

#[test]
fn a_struct_declares_the_lifetimes_its_fields_use() {
    assert_eq!(
        ok("struct View<'a>(data [&'a]u8, bytes [&'a mut]u8)"),
        "struct View<'a>(\n    data [&'a]u8,\n    bytes [&'a mut]u8,\n)"
    );
}

#[test]
fn a_char_is_not_a_lifetime() {
    assert_eq!(function("f() => 'a'"), "f() none {\n    'a'\n}");
    assert_eq!(function("f<'a>(x &'a int) => '_'"), "f<'a>(x &'a int) none {\n    '_'\n}");
}

#[test]
fn lifetimes_go_before_type_parameters() {
    assert_fault("f<T, 'a>(a &'a T) => a", "LifetimeAfterTypeParameter");
}

#[test]
fn static_cannot_be_declared() {
    assert_fault("f<'static>(a int) => a", "StaticLifetimeDeclared");
}

#[test]
fn a_named_lifetime_must_be_declared() {
    assert_fault("pick(a &'a int) &'a int => a", "UndeclaredLifetime");
    assert_fault("struct View(data &'a int)", "UndeclaredLifetime");
    // `'static` and `'_` need no declaration
    assert!(faults_of("f(a &'static int, b &'_ int) {}").is_empty());
}

#[test]
fn a_lifetime_is_declared_once() {
    assert_fault("f<'a, 'a>() {}", "DuplicateLifetime");
}

#[test]
fn a_lifetime_needs_something_to_name() {
    assert!(!faults_of("f<'a>(a &'a) {}").is_empty());
    assert!(!faults_of("f<'a>(a ['a]u8) {}").is_empty());
}
