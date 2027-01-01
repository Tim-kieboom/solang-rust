//! `#[if(test)]` and `#![if(test)]` (GRAMMAR 5.11): what is built for tests only.

use super::root_file;
use crate::{Compiler, MemoryFileSystem, Mode};

/// The names of the faults of the files of a crate, compiled in `mode`.
fn faults_in(mode: Mode, files: &[(&str, &str)]) -> Vec<&'static str> {
    let mut file_system = MemoryFileSystem::new();
    for (path, source) in files {
        file_system.file(path, source);
    }
    let mut compiler = Compiler::new(mode);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    compiler.faults().iter().map(|fault| fault.name()).collect()
}

fn faults(mode: Mode, source: &str) -> Vec<&'static str> {
    faults_in(mode, &[(root_file(source), source)])
}

#[track_caller]
fn only_in_tests(source: &str, without: &[&str]) {
    assert_eq!(faults(Mode::Test, source), [] as [&str; 0], "{source}");
    assert_eq!(faults(Mode::Normal, source), without, "{source}");
}

#[test]
fn a_function_for_tests_is_not_built_otherwise() {
    only_in_tests(
        "#[if(test)]\nhelper() int => 1\nf() int => helper()",
        &["UnknownName"],
    );
    // two items of one name, of which a normal build has one
    only_in_tests("#[if(test)]\nstruct Only(x int)\nf() {}", &[]);
}

#[test]
fn a_method_for_tests_is_not_built_otherwise() {
    only_in_tests(
        "struct P(x int)\nP::{\n    #[if(test)]\n    peek(&this) int => this.x\n}\nf(p &P) int => p.peek()",
        &["UnknownItem"],
    );
    only_in_tests(
        "struct P(x int)\n#[if(test)]\nP::{\n    peek(&this) int => this.x\n}\nf(p &P) int => p.peek()",
        &["UnknownItem"],
    );
}

#[test]
fn an_import_for_tests_is_not_read_otherwise() {
    only_in_tests(
        "#[if(test)]\nimport std.ffi.CInt\nf(a CInt) {}",
        &["UnknownName"],
    );
}

#[test]
fn a_whole_file_can_be_for_tests() {
    let files = [
        ("<crate>/src/main.sol", "pub main() { helper() }"),
        ("<crate>/src/helper.sol", "#![if(test)]\nhelper() {}"),
    ];
    assert_eq!(faults_in(Mode::Test, &files), [] as [&str; 0]);
    assert_eq!(faults_in(Mode::Normal, &files), ["UnknownName"]);
}

#[test]
fn a_condition_that_is_not_built_is_said_not_ignored() {
    for source in [
        "#[if(debug)]\nf() {}",
        "#[if(test, debug)]\nf() {}",
        "#[if]\nf() {}",
        "struct P(\n    #[if(test)]\n    x int,\n)",
        "enum E(\n    A,\n    #[if(test)]\n    B,\n)",
    ] {
        assert_eq!(
            faults(Mode::Normal, source),
            ["NotYetSupported"],
            "{source}"
        );
    }
}
