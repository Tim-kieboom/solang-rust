//! The walk and the parser over a crate that only exists in memory. The rules are those of `discover.rs`;
//! these tests show that they do not depend on the disk.

use std::path::{Path, PathBuf};

use ast::GlobalContext;
use utils::collections::shared_str::SharedStrFactory;

use crate::{
    CompileFault, DriverFaultKind, MemoryFileSystem, Mode, ParsedCrate, compile_faults,
    discover::discover, parse_crate_with,
};

const ROOT: &str = "<crate>";

fn crate_in_memory() -> MemoryFileSystem {
    let mut file_system = MemoryFileSystem::new();
    file_system
        .file("<crate>/src/main.sol", "main() {}")
        .file("<crate>/src/b.sol", "second() {}")
        .file("<crate>/src/a.sol", "first() {}")
        .file("<crate>/src/net/client.sol", "connect() {}")
        .file("<crate>/src/test_a.sol", "check() {}")
        .file("<crate>/src/bench_a.sol", "measure() {}")
        .file("<crate>/tests/test_api.sol", "api() {}")
        .file("<crate>/src/notes.txt", "not source");
    file_system
}

fn paths(file_system: &MemoryFileSystem, mode: Mode) -> Vec<String> {
    discover(file_system, Path::new(ROOT), mode)
        .files
        .iter()
        .map(|file| file.path.to_string_lossy().into_owned())
        .collect()
}

fn parse(file_system: &MemoryFileSystem, mode: Mode) -> (ParsedCrate, GlobalContext) {
    let mut context = GlobalContext::new();
    let mut factory = SharedStrFactory::new();
    let parsed = parse_crate_with(
        file_system,
        Path::new(ROOT),
        mode,
        &mut context,
        &mut factory,
    );
    (parsed, context)
}

#[test]
fn the_walk_order_is_the_same_as_on_disk() {
    assert_eq!(
        paths(&crate_in_memory(), Mode::Normal),
        [
            "<crate>/src/main.sol",
            "<crate>/src/a.sol",
            "<crate>/src/b.sol",
            "<crate>/src/net/client.sol",
        ]
    );
}

#[test]
fn test_mode_reads_test_files_and_the_tests_folder() {
    assert_eq!(
        paths(&crate_in_memory(), Mode::Test),
        [
            "<crate>/src/main.sol",
            "<crate>/src/a.sol",
            "<crate>/src/b.sol",
            "<crate>/src/bench_a.sol",
            "<crate>/src/test_a.sol",
            "<crate>/src/net/client.sol",
            "<crate>/tests/test_api.sol",
        ]
    );
}

#[test]
fn hidden_folders_and_links_are_skipped_in_memory_too() {
    let mut file_system = crate_in_memory();
    file_system
        .file("<crate>/src/.hidden/secret.sol", "")
        .link("<crate>/src/alias.sol")
        .link("<crate>/src/linked");

    assert_eq!(paths(&file_system, Mode::Normal).len(), 4);
}

#[test]
fn a_crate_in_memory_is_parsed_with_virtual_paths() {
    let (parsed, context) = parse(&crate_in_memory(), Mode::Normal);

    let paths: Vec<PathBuf> = parsed.files.iter().map(|file| file.path.clone()).collect();
    assert_eq!(paths[0], Path::new("<crate>/src/main.sol"));
    assert_eq!(paths[3], Path::new("<crate>/src/net/client.sol"));
    assert!(compile_faults(&parsed, &context).is_empty());

    let registered = context
        .root_crate()
        .files
        .get(parsed.files[1].id)
        .expect("registered");
    assert_eq!(&**registered, Path::new("<crate>/src/a.sol"));

    assert_eq!(parsed.files[0].source, b"main() {}");
    assert_eq!(parsed.files[3].package, Path::new("src/net"));
    assert_eq!(parsed.files[3].file.items.len(), 1);
}

#[test]
fn a_file_that_fails_to_parse_does_not_stop_the_others() {
    let mut file_system = crate_in_memory();
    file_system.file("<crate>/src/a.sol", "first(a int, b) int => a");

    let (parsed, context) = parse(&file_system, Mode::Normal);
    assert_eq!(parsed.files.len(), 4);
    assert!(!compile_faults(&parsed, &context).is_empty());
}

#[test]
fn a_crate_without_a_root_file_is_a_fault_in_memory_too() {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/helper.sol", "one() {}");

    let (parsed, context) = parse(&file_system, Mode::Normal);
    assert_eq!(parsed.files.len(), 1);
    assert!(
        parsed
            .faults
            .iter()
            .any(|fault| matches!(fault.kind, DriverFaultKind::MissingCrateRoot))
    );
    assert!(matches!(
        compile_faults(&parsed, &context)[0],
        CompileFault::Driver(_)
    ));
}

#[test]
fn an_unreadable_folder_is_a_fault_and_the_walk_goes_on() {
    let mut file_system = crate_in_memory();
    file_system.unreadable_folder("<crate>/src/locked");

    let (parsed, _) = parse(&file_system, Mode::Normal);
    assert_eq!(parsed.files.len(), 4);
    assert_eq!(parsed.faults.len(), 1);
    assert!(matches!(parsed.faults[0].kind, DriverFaultKind::Io(_)));
}

#[test]
fn a_missing_crate_folder_is_two_faults_and_no_files() {
    let (parsed, _) = parse(&MemoryFileSystem::new(), Mode::Normal);
    assert!(parsed.files.is_empty());
    assert_eq!(parsed.faults.len(), 2);
}
