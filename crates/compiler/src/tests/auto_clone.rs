//! `AutoClone` (GRAMMAR 5.14, docs/PRELUDE.md 2): the types that are copied where others are moved.

use faults::Faultable;
use typeck::TypeFaultTag;

use super::typeck_items::compiled;
use crate::CompileFault;

/// A function that takes what is `AutoClone` only.
const TAKES: &str = "takes<T: AutoClone>(value T) {}\n";

fn type_faults(source: &str) -> Vec<TypeFaultTag> {
    let (compiler, _) = compiled(source);
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect()
}

#[track_caller]
fn copied(source: &str) {
    assert_eq!(type_faults(&format!("{TAKES}{source}")), [], "{source}");
}

#[track_caller]
fn moved(source: &str) {
    assert_eq!(
        type_faults(&format!("{TAKES}{source}")),
        [TypeFaultTag::BoundNotMet],
        "{source}"
    );
}

#[test]
fn numbers_bools_chars_and_shared_references_are_copied() {
    copied(
        "f(a int, b u8, c f64, d bool, e char) {\n    takes(a)\n    takes(b)\n    takes(c)\n    takes(d)\n    takes(e)\n}",
    );
    copied("f(a &int, b &str, c &[dyn]int) {\n    takes(a)\n    takes(b)\n    takes(c)\n}");
    copied("import std.ffi.CInt\nf(a CInt) {\n    takes(a)\n}");
}

#[test]
fn pointers_are_copied() {
    copied(
        "import std.ptr.{Ptr, PtrMut}\nf(a Ptr<u8>, b PtrMut<[dyn]int>) {\n    takes(a)\n    takes(b)\n}",
    );
}

#[test]
fn what_owns_or_borrows_alone_is_moved() {
    moved("f(a &mut int) {\n    takes(a)\n}");
    moved("f(a [dyn]int) {\n    takes(a)\n}");
}

#[test]
fn a_type_of_the_program_is_copied_when_it_says_so() {
    moved("struct Point(x int)\nf(a Point) {\n    takes(a)\n}");
    copied("struct Point(x int)::{ impl AutoClone {} }\nf(a Point) {\n    takes(a)\n}");
    moved("enum Colour(Red, Green)\nf(a Colour) {\n    takes(a)\n}");
    copied("enum Colour(Red, Green)::{ impl AutoClone {} }\nf(a Colour) {\n    takes(a)\n}");
    moved("type Metres := distinct int\nf(a Metres) {\n    takes(a)\n}");
}

#[test]
fn an_option_a_result_and_a_tuple_are_copied_when_their_parts_are() {
    copied(
        "f(a ?int, b Res<int, bool>, c (int, bool)) {\n    takes(a)\n    takes(b)\n    takes(c)\n}",
    );
    moved("f(a ?[dyn]int) {\n    takes(a)\n}");
    moved("f(a Res<int, [dyn]int>) {\n    takes(a)\n}");
    moved("f(a (int, [dyn]int)) {\n    takes(a)\n}");
}

#[test]
fn a_bounded_type_parameter_is_copied() {
    copied("f<T: AutoClone>(a T, b ?T) {\n    takes(a)\n    takes(b)\n}");
    moved("f<T>(a T) {\n    takes(a)\n}");
}

#[test]
fn a_type_with_a_part_that_is_moved_cannot_be_copied() {
    for source in [
        "struct Bag(items [dyn]int)::{ impl AutoClone {} }",
        "enum Held(Some([dyn]int), Nothing)::{ impl AutoClone {} }",
        "type Items := distinct [dyn]int\nItems::{ impl AutoClone {} }",
    ] {
        assert_eq!(
            type_faults(source),
            [TypeFaultTag::CannotDerive],
            "{source}"
        );
    }
}

#[test]
fn a_part_of_an_unbounded_type_is_neither_copied_nor_clone() {
    assert_eq!(
        type_faults("struct Holder<T>(value T)\nHolder<T>::{ impl AutoClone {} }"),
        [TypeFaultTag::BoundNotMet, TypeFaultTag::CannotDerive]
    );
}

/// 5.16: `AutoClone` has `Clone` as its supertrait, so a type that is not `Clone` cannot say it is copied.
#[test]
fn a_type_that_is_not_clone_cannot_be_auto_clone() {
    assert_eq!(
        type_faults("#[no(Clone)]\nstruct Point(x int)::{ impl AutoClone {} }"),
        [TypeFaultTag::BoundNotMet]
    );
    // a struct holding an `&mut T` is not `Clone`, and that part is not copied either
    let faults = type_faults("struct Held(x &mut int)::{ impl AutoClone {} }");
    assert!(faults.contains(&TypeFaultTag::BoundNotMet), "{faults:?}");
}

#[test]
fn what_is_bound_to_be_auto_clone_is_clone_too() {
    copied("same<T: Clone>(value T) {}\nf<T: AutoClone>(value T) {\n    same(value)\n}");
}

#[test]
fn a_pointer_is_copied_whatever_it_points_at() {
    copied(
        "import std.ptr.Ptr\nf<T>(a Ptr<T>) {\n    takes(a)\n}\nstruct Held<T>(p Ptr<T>)::{ impl AutoClone {} }",
    );
}

#[test]
fn the_bounds_of_a_head_make_the_type_clone() {
    copied("struct Holder<T>(value T)\nHolder<T>::where T: AutoClone { impl AutoClone {} }");
}
