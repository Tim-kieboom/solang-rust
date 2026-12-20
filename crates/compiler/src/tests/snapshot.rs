//! Snapshot tests: a stage's output as text, compared with a file that is kept in the repository.
//!
//! When the output changes on purpose, run the tests with `UPDATE_SNAPSHOTS=1` and read the diff of the snapshot
//! files before committing them.

use std::{
    fs,
    path::{Path, PathBuf},
};

use ast::GlobalContext;
use utils::collections::shared_str::SharedStrFactory;

use crate::{MemoryFileSystem, Mode, collect_parsed, compile_faults, parse_crate_with};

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

const CRATE_NAME: &str = "testMol";
const VIRTUAL_ROOT: &str = "<testMol>";

/// The files of `testMol/src/simple` in a crate of their own, so the snapshot does not depend on the rest of
/// the test project (its `main.sol` is edited all the time).
fn simple_package() -> MemoryFileSystem {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testMol/src/simple");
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
    let mut context = GlobalContext::new();
    let mut factory = SharedStrFactory::new();
    let parsed = parse_crate_with(
        &file_system,
        Path::new(VIRTUAL_ROOT),
        Mode::Test,
        &mut context,
        &mut factory,
    );
    assert!(
        compile_faults(&parsed, &context).is_empty(),
        "the simple package parses without faults"
    );

    let (map, faults) = collect_parsed(&parsed, &context, CRATE_NAME);
    assert!(faults.is_empty(), "{faults:?}");

    let files = &context.root_crate().files;
    let prefix = format!("{VIRTUAL_ROOT}/");
    let text = collect::visualize::map_to_code(&map, |file| {
        let path = files
            .get(file)
            .map(|path| path.to_string_lossy().into_owned());
        let path = path.unwrap_or_default();
        path.strip_prefix(&prefix).unwrap_or(&path).to_string()
    });
    assert_snapshot("simple_def_map", &text);
}
