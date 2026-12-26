//! A fault about a type points at the type that is wrong, not at the declaration around it.

use faults::Faultable;

use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

/// The source text each lowering fault of `source` points at.
fn lowering_fault_texts(source: &str) -> Vec<&str> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    let earlier: Vec<_> = compiler
        .faults()
        .iter()
        .filter(|fault| !matches!(fault, CompileFault::Lower(_) | CompileFault::Type(_)))
        .collect();
    assert!(earlier.is_empty(), "{source}\n{earlier:?}");

    compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Lower(fault) => {
                let span = fault.span();
                let line = source.lines().nth(span.start.line - 1).expect("the line");
                assert_eq!(span.start.line, span.end.line, "{source}");
                Some(&line[span.start.offset..span.end.offset])
            }
            _ => None,
        })
        .collect()
}

fn assert_points_at(source: &str, expected: &[&str]) {
    assert_eq!(lowering_fault_texts(source), expected, "{source}");
}

#[test]
fn an_unknown_type_of_a_parameter_or_result() {
    assert_points_at("f(x Missing) {}", &["Missing"]);
    assert_points_at("f() Missing {\n    f()\n}", &["Missing"]);
}

#[test]
fn an_unknown_type_inside_another_type() {
    assert_points_at("f(x ?Missing) {}", &["Missing"]);
    assert_points_at("f(x &mut Missing) {}", &["Missing"]);
    assert_points_at("f(x **Missing) {}", &["Missing"]);
    assert_points_at("f(x &&Missing) {}", &["Missing"]);
    assert_points_at("f(x [dyn]Missing) {}", &["Missing"]);
    assert_points_at("f(x (int, Missing)) {}", &["Missing"]);
    assert_points_at("f(x Fn(Missing) int) {}", &["Missing"]);
    assert_points_at(
        "struct Box<T>(value T)\nf(x Box<Box<Missing>>) {}",
        &["Missing"],
    );
}

#[test]
fn an_unknown_type_of_a_field_and_in_a_body() {
    assert_points_at("struct Data(a int, b Missing)", &["Missing"]);
    assert_points_at("f() {\n    x Missing := 1\n}", &["Missing"]);
}
