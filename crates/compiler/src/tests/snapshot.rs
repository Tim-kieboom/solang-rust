//! Snapshot tests: a stage's output as text, compared with a file that is kept in the repository.
//!
//! When the output changes on purpose, run the tests with `UPDATE_SNAPSHOTS=1` and read the diff of the snapshot
//! files before committing them.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{Compiler, MemoryFileSystem, Mode};

const UPDATE_VARIABLE: &str = "UPDATE_SNAPSHOTS";

fn snapshot_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/tests/snapshots")
        .join(format!("{name}.txt"))
}

pub(crate) fn assert_snapshot(name: &str, actual: &str) {
    let path = snapshot_path(name);

    if std::env::var_os(UPDATE_VARIABLE).is_some() {
        fs::write(&path, actual).expect("the snapshot is written");
        return;
    }

    let expected = fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "no snapshot {}: run the tests with {UPDATE_VARIABLE}=1 to create it",
            path.display()
        )
    });

    if expected != actual {
        let first_difference = expected
            .lines()
            .zip(actual.lines())
            .position(|(left, right)| left != right)
            .unwrap_or_else(|| expected.lines().count().min(actual.lines().count()));
        panic!(
            "snapshot {name} differs from {} at line {}:\n  expected: {:?}\n  actual:   {:?}\nrun the tests with {UPDATE_VARIABLE}=1 to accept the new output",
            path.display(),
            first_difference + 1,
            expected.lines().nth(first_difference),
            actual.lines().nth(first_difference),
        );
    }
}

const CRATE_NAME: &str = "testSolang";
const VIRTUAL_ROOT: &str = "<testSolang>";

/// The files of `fixtures/simple` (a frozen copy of the old `testSolang/src/simple`) in a crate of their own, so the
/// snapshot does not depend on `testSolang`, which follows the grammar and has packages the parser cannot read yet.
fn simple_package() -> MemoryFileSystem {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/simple");
    let mut names: Vec<PathBuf> = fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "sol"))
        .collect();
    names.sort();

    let mut file_system = MemoryFileSystem::new();
    file_system.file(format!("{VIRTUAL_ROOT}/src/main.sol"), "main() {}");
    for path in names {
        let name = path
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        let content = fs::read(&path).expect("the file is read");
        file_system.file(format!("{VIRTUAL_ROOT}/src/simple/{name}"), content);
    }
    file_system
}

#[test]
fn the_def_map_of_the_simple_package() {
    let file_system = simple_package();
    let mut compiler = Compiler::new(Mode::Test);
    let parsed = compiler.parse_only(Path::new(VIRTUAL_ROOT), &file_system);

    assert!(
        compiler.faults.is_empty(),
        "the simple package parses without faults"
    );

    let map = compiler
        .collect(&parsed, CRATE_NAME)
        .expect("the crate collects");
    assert!(compiler.faults.is_empty(), "{:?}", compiler.faults);

    let files = compiler.ast_context.sources();
    let text = collect::visualize::map_to_code(&map, |file| file_name(files, file));
    assert_snapshot("simple_def_map", &text);
}

/// A file as the snapshots write it: relative to the virtual root, so no machine shows in the text.
fn file_name(files: &utils::span::SourceMap, file: utils::span::FileId) -> String {
    let prefix = format!("{VIRTUAL_ROOT}/");
    let path = files
        .get(file)
        .map(|path| path.to_string_lossy().into_owned());
    let path = path.unwrap_or_default();
    path.strip_prefix(&prefix).unwrap_or(&path).to_string()
}

#[test]
fn the_ast_of_the_simple_package() {
    let file_system = simple_package();
    let mut compiler = Compiler::new(Mode::Test);
    let parsed = compiler.parse_only(Path::new(VIRTUAL_ROOT), &file_system);
    assert!(compiler.faults.is_empty(), "{:?}", compiler.faults);

    let files = compiler.ast_context.sources();
    let mut text = String::new();
    for parsed_file in parsed.files() {
        text.push_str(&format!("// file {}\n", file_name(files, parsed_file.id())));
        text.push_str(&ast::visualize::file_to_code(
            compiler
                .ast_context
                .get_crate(parsed.krate())
                .expect("the crate"),
            parsed_file.file(),
        ));
        text.push('\n');
    }
    assert_snapshot("simple_ast", &text);
}

#[test]
fn the_imports_of_the_simple_package_resolve() {
    let file_system = simple_package();
    let mut compiler = Compiler::new(Mode::Test);
    compiler.load_standard().expect("std loads");
    let krate = compiler
        .compile_crate_with(CRATE_NAME, VIRTUAL_ROOT, &file_system)
        .expect("the crate is added");

    let files = compiler.ast_context.sources();
    let text = crate::imports_to_code(compiler.crates(), krate, |file| file_name(files, file));
    assert_snapshot("simple_resolve", &text);
}

#[test]
fn the_imports_of_a_crate_with_packages_and_std() {
    let mut file_system = MemoryFileSystem::new();
    file_system
        .file(
            format!("{VIRTUAL_ROOT}/src/main.sol"),
            "import crate.net.Client\nimport crate.net.{connect, missing}\nimport std.io.IoError\nimport crate.nowhere.Thing\nmain() {}",
        )
        .file(
            format!("{VIRTUAL_ROOT}/src/net/client.sol"),
            "pub struct Client(id int)\npub connect() {}\nsecret() {}",
        );

    let mut compiler = Compiler::new(Mode::Test);
    compiler.load_standard().expect("std loads");
    let krate = compiler
        .compile_crate_with(CRATE_NAME, VIRTUAL_ROOT, &file_system)
        .expect("the crate is added");

    let files = compiler.ast_context.sources();
    let text = crate::imports_to_code(compiler.crates(), krate, |file| file_name(files, file));
    assert_snapshot("packages_resolve", &text);
}
