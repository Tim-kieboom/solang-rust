//! The right number of faults: separate mistakes all show, and one mistake gives one fault.

use faults::DisplayErrorMode;

use crate::{Compiler, MemoryFileSystem, Mode};

/// `Name line` of every fault of `source`, in the order of the lines.
fn counted(source: &str) -> Vec<String> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/lib.sol", source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");

    let mut faults: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| {
            let shown = fault.display(compiler.ast_context().sources(), DisplayErrorMode::NONE);
            let name = shown
                .split_once('[')
                .and_then(|(_, rest)| rest.split_once(']'))
                .map_or("", |(name, _)| name);
            (fault.span().start.line, name.to_owned())
        })
        .collect();
    faults.sort();
    faults
        .into_iter()
        .map(|(line, name)| format!("{name} {line}"))
        .collect()
}

fn gives(source: &str, expected: &[&str]) {
    assert_eq!(counted(source), expected, "{source}");
}

const TAKE: &str = "take(s str) {}\n";

#[test]
fn a_mistake_in_one_body_does_not_hide_one_in_another() {
    let moved = "b(s str) {\n    take(s)\n    take(s)\n}\n";
    let borrowed = "c() {\n    mut x := 1\n    r := &x\n    x = 2\n    y := *r\n}\n";

    gives(
        &format!("a() int => true\n{moved}{TAKE}"),
        &["MismatchedTypes 1", "UseAfterMove 4"],
    );
    gives(
        &format!("{moved}{borrowed}{TAKE}"),
        &["UseAfterMove 3", "BorrowConflict 8"],
    );
    gives(
        &format!("a() {{ nope() }}\n{borrowed}"),
        &["UnknownName 1", "BorrowConflict 5"],
    );
}

/// What is moved or borrowed in a body with a fault is not to be trusted.
#[test]
fn a_body_with_a_fault_is_not_checked_for_moves() {
    gives(
        &format!("b(s str) {{\n    n int := true\n    take(s)\n    take(s)\n}}\n{TAKE}"),
        &["MismatchedTypes 2"],
    );
}

#[test]
fn a_wrong_name_of_an_argument_or_a_field_is_one_mistake() {
    gives("g(a int) {}\nf() { g(b: 1) }\n", &["UnknownArgument 2"]);
    gives(
        "struct P(x int)\nf() { a := P(y: 1) }\n",
        &["UnknownItem 2"],
    );
}

#[test]
fn a_wrong_count_of_type_arguments_is_one_mistake() {
    gives(
        "g<T>() {}\nf() { g<int, int>() }\n",
        &["TypeArgumentCount 2"],
    );
}

#[test]
fn what_a_broken_line_would_have_declared_is_not_reported_as_unknown() {
    let faults = counted("f() {\n    x := )\n    y := x + 1\n}\nh() int => true\n");

    assert_eq!(faults.len(), 2, "{faults:?}");
    assert!(faults[0].ends_with(" 2"), "{faults:?}");
    assert_eq!(faults[1], "MismatchedTypes 5");
}

#[test]
fn a_bracket_that_is_not_closed_is_one_fault() {
    let faults = counted("f() {\n    x := (1 + 2\n    y := x\n}\ng() {}\n");

    assert_eq!(faults.len(), 1, "{faults:?}");
}

#[test]
fn a_method_of_an_unknown_type_is_one_mistake() {
    gives("Nope::get() {}\n", &["UnresolvedType 1"]);
    gives("Nope::get(&this) int => 1\n", &["UnresolvedType 1"]);
    // said again in its own signature, it is still the one missing type
    gives("Nope::make(a Nope) {}\n", &["UnresolvedType 1"]);
}

#[test]
fn another_unknown_name_next_to_a_method_of_an_unknown_type_still_shows() {
    gives(
        "Nope::get(a Other) {}\n",
        &["UnknownName 1", "UnresolvedType 1"],
    );
    gives(
        "Nope::get() {}\nf(a Nope) {}\n",
        &["UnresolvedType 1", "UnknownName 2"],
    );
}
