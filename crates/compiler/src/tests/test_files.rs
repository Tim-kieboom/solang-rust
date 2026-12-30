//! Test files are a layer above their package (GRAMMAR 2.1, O180): they see the package, and the package never
//! sees their items.

use collect::CollectFaultTag;
use faults::Faultable;

use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

/// The faults of a crate of `files` built in test mode: the file each is in, and what it is.
fn faults(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut file_system = MemoryFileSystem::new();
    for (path, source) in files {
        file_system.file(format!("<crate>/{path}"), source);
    }
    let mut compiler = Compiler::new(Mode::Test);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiled");
    compiler
        .faults()
        .iter()
        .map(|fault| {
            let kind = match fault {
                CompileFault::Collect(fault) => format!("{:?}", fault.kind().tag()),
                CompileFault::Resolve(fault) => format!("{:?}", fault.kind().tag()),
                CompileFault::Lower(fault) => format!("{:?}", fault.kind().tag()),
                CompileFault::Type(fault) => format!("{:?}", fault.kind().tag()),
                other => format!("{other:?}"),
            };
            let span = fault.span();
            let path = compiler.ast_context().sources().get(span.path).ok();
            let name = path.and_then(|path| path.file_name());
            let name = name.map(|name| name.to_string_lossy().into_owned());
            (name.unwrap_or_default(), kind)
        })
        .collect()
}

#[test]
fn a_test_file_sees_the_package_and_the_other_test_files() {
    let found = faults(&[
        ("src/lib.sol", "double(a int) int => a * 2"),
        ("src/test_a.sol", "helper() int => double(2)"),
        ("src/test_b.sol", "other() int => helper()"),
    ]);
    assert_eq!(found, []);
}

#[test]
fn a_local_of_the_package_is_not_shadowed_by_a_test_helper() {
    let found = faults(&[
        ("src/lib.sol", "f() int {\n    line := 1\n    line\n}"),
        ("src/test_a.sol", "line() int => 1"),
    ]);
    assert_eq!(found, []);
}

#[test]
fn a_local_of_a_test_file_shadows_either_layer() {
    let found = faults(&[
        ("src/lib.sol", "line() int => 1"),
        ("src/test_a.sol", "f() {\n    line := 1\n}"),
    ]);
    assert_eq!(found, [("test_a.sol".into(), "ShadowedName".into())]);
}

#[test]
fn the_package_does_not_see_what_a_test_file_declares() {
    let found = faults(&[
        ("src/lib.sol", "f() int => helper()"),
        ("src/test_a.sol", "helper() int => 1"),
    ]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "lib.sol");
}

#[test]
fn a_test_item_with_the_name_of_a_package_item_is_the_duplicate() {
    let duplicate = format!("{:?}", CollectFaultTag::DuplicateItem);
    // whichever of the two files comes first
    for test_file in ["src/test_a.sol", "src/z/test_a.sol"] {
        let (folder, _) = test_file.rsplit_once('/').unwrap();
        let package = format!("{folder}/zz.sol");
        let found = faults(&[
            ("src/lib.sol", ""),
            (test_file, "helper() int => 1"),
            (&package, "helper() int => 2"),
        ]);
        assert_eq!(found, [("test_a.sol".into(), duplicate.clone())]);
    }
}
