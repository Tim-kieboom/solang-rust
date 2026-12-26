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
fn a_fault_of_one_place() {
    let shown = shown(&[("<crate>/src/lib.sol", "f() int => true\n")]);

    let expected = "\
Error[MismatchedTypes]: a value of the wrong type
  at <crate>/src/lib.sol:1:9
  1.│ f() int => true
    │         ^^^^^^^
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
