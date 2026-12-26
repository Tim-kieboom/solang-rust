//! The whole text of a fault: the other tests name kinds only, and would not see a vague message.

use faults::DisplayErrorMode;

use crate::{Compiler, MemoryFileSystem, Mode};

/// The text of every fault of the crate made of `files`, with previews.
fn shown(files: &[(&str, &str)]) -> Vec<String> {
    let mut file_system = MemoryFileSystem::new();
    for (path, source) in files {
        file_system.file(*path, *source);
    }
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");

    compiler
        .faults()
        .iter()
        .map(|fault| {
            fault.display(
                compiler.ast_context().sources(),
                DisplayErrorMode::WITH_PREVIEW,
            )
        })
        .collect()
}

#[test]
fn a_wrong_argument_shows_the_parameter_that_asked_for_the_type() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "scale(by int) int => by\nf() int => scale(true)\n",
    )]);

    let expected = "\
Error[MismatchedTypes]: expected `int`, found `bool`
  at <crate>/src/lib.sol:2:18
  1.│ scale(by int) int => by
    │          --- the parameter `by` is `int`
  2.│ f() int => scale(true)
    │                  ^^^^ this is `bool`
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_wrong_result_shows_the_return_type() {
    let shown = shown(&[("<crate>/src/lib.sol", "f() int => true\n")]);

    let expected = "\
Error[MismatchedTypes]: expected `int`, found `bool`
  at <crate>/src/lib.sol:1:9
  1.│ f() int => true
    │     --- the result is `int`
    │         ^^^^^^^ this is `bool`
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_change_of_an_immutable_local_shows_its_declaration() {
    let shown = shown(&[("<crate>/src/lib.sol", "f() {\n    x := 1\n    x = 2\n}\n")]);

    let expected = "\
Error[AssignToImmutable]: `x` is not `mut`, so it cannot be changed
  at <crate>/src/lib.sol:3:5
  2.│     x := 1
    │     - declared here without `mut`
  3.│     x = 2
    │     ^^^^^
";
    assert_eq!(shown, [expected]);
}

#[test]
fn an_unknown_field_names_the_type_that_was_searched() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "struct Point(x int)\nf(p Point) int => p.y\n",
    )]);

    let expected = "\
Error[UnknownItem]: `Point` has no `y`
  at <crate>/src/lib.sol:2:19
  2.│ f(p Point) int => p.y
    │                   ^^^
";
    assert_eq!(shown, [expected]);
}

#[test]
fn an_unmet_bound_shows_the_type_and_where_the_bound_is_written() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "trait Show { show(&this) int }\nstruct P(x int)\nshown<T: Show>(it T) {}\nf() { shown(P(x: 1)) }\n",
    )]);

    let expected = "\
Error[BoundNotMet]: `P` does not implement `Show`
  at <crate>/src/lib.sol:4:7
  3.│ shown<T: Show>(it T) {}
    │          ---- required by this bound
  4.│ f() { shown(P(x: 1)) }
    │       ^^^^^^^^^^^^^^
";
    assert_eq!(shown, [expected]);
}

#[test]
fn an_item_defined_twice_shows_both_places() {
    let shown = shown(&[("<crate>/src/lib.sol", "f() {}\ng() {}\nf() {}\n")]);

    let expected = "\
Error[DuplicateItem]: the value `f` is defined twice in this package; both can be seen from one file
  at <crate>/src/lib.sol:3:1
  1.│ f() {}
    │ ------ first defined here
  3.│ f() {}
    │ ^^^^^^
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_member_defined_twice_across_packages_shows_the_other_file() {
    let shown = shown(&[
        (
            "<crate>/src/lib.sol",
            "import crate.util.{Point}\nPoint::get(&this) {}\n",
        ),
        (
            "<crate>/src/util/util.sol",
            "pub struct Point()\nPoint::get(&this) {}\n",
        ),
    ]);

    let expected = "\
Error[DuplicateItem]: `get` is already a member of this type
  at <crate>/src/lib.sol:2:1
  2.│ Point::get(&this) {}
    │ ^^^^^^^^^^^^^^^^^^^^
  at <crate>/src/util/util.sol:2:1
  2.│ Point::get(&this) {}
    │ -------------------- first defined here
";
    assert_eq!(shown, [expected]);
}

/// The header of the only fault of `source`.
fn header(source: &str) -> String {
    let shown = shown(&[("<crate>/src/lib.sol", source)]);
    assert_eq!(shown.len(), 1, "{shown:?}");
    shown[0].lines().next().unwrap_or_default().to_owned()
}

#[test]
fn a_borrow_fault_names_the_variable() {
    assert_eq!(
        header("f() {\n    mut x := 1\n    a := &x\n    x = 2\n    b := *a\n}\n"),
        "Error[BorrowConflict]: `x` is at odds with a borrow that is still in use: a `&mut` is alone, and what is borrowed is not changed"
    );
    assert_eq!(
        header("f(p &str) {}\ng(s str) {\n    t := s\n    f(&s)\n}\n"),
        "Error[UseAfterMove]: `s` was moved and is used again"
    );
}

#[test]
fn a_fault_names_the_type_or_the_name_it_is_about() {
    let cases = [
        (
            "f(a int) {}\ng() { f(1, 2) }\n",
            "Error[UnexpectedArgument]: there is no parameter for this argument: there are 1",
        ),
        (
            "type A := A\n",
            "Error[TypeCycle]: the type `A` names itself",
        ),
        (
            "unsafe g() {}\nf() { g() }\n",
            "Error[UnsafeCall]: `g` is `unsafe`: it is called in an `unsafe` block",
        ),
        (
            "f(n int) int => match n {\n    1 => 1,\n}\n",
            "Error[NonExhaustiveMatch]: the `match` does not cover every value of `int`",
        ),
        (
            "struct P(x int)\nf() { p := P(1) }\n",
            "Error[StructPositionalArg]: the struct `P` takes named arguments only",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(header(source), expected, "{source}");
    }
}

#[test]
fn a_result_type_that_is_not_written_is_not_pointed_at() {
    let shown = shown(&[("<crate>/src/lib.sol", "f() {\n    return 1\n}\n")]);

    let expected = "\
Error[MismatchedTypes]: expected `none`, found an integer
  at <crate>/src/lib.sol:2:12
  2.│     return 1
    │            ^ this is an integer
  = note: the result is `none`
";
    assert_eq!(shown, [expected]);
}
