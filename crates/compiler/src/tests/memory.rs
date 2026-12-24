//! The walk and the parser over a crate that only exists in memory. The rules are those of `discover.rs`;
//! these tests show that they do not depend on the disk.

use std::path::{Path, PathBuf};

use ast::AstContext;

use crate::{
    CompileFault, Compiler, DriverFaultKind, DriverFaultTag, MemoryFileSystem, Mode, ParsedCrate,
    discover::discover,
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

fn parse(
    file_system: &MemoryFileSystem,
    mode: Mode,
) -> (ParsedCrate, AstContext, Vec<crate::DriverFault>) {
    let mut compiler = Compiler::new(mode);
    let parsed = compiler.parse_only(Path::new(ROOT), file_system);
    let (context, faults) = (compiler.ast_context, compiler.faults);
    let faults = faults
        .into_iter()
        .filter_map(|fault| match fault {
            CompileFault::Driver(fault) => Some(fault),
            _ => None,
        })
        .collect();

    (parsed, context, faults)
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
    let (parsed, context, faults) = parse(&crate_in_memory(), Mode::Normal);

    let paths: Vec<PathBuf> = parsed.files.iter().map(|file| file.path.clone()).collect();
    assert_eq!(paths[0], Path::new("<crate>/src/main.sol"));
    assert_eq!(paths[3], Path::new("<crate>/src/net/client.sol"));
    assert!(faults.is_empty());

    let registered = context
        .sources()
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

    let mut compiler = Compiler::new(Mode::Normal);
    let parsed = compiler.parse_only(Path::new(ROOT), &file_system);
    assert_eq!(parsed.files.len(), 4);
    assert!(
        compiler
            .faults()
            .iter()
            .any(|fault| matches!(fault, CompileFault::Parse(_)))
    );
}

#[test]
fn a_crate_without_a_root_file_is_a_fault_in_memory_too() {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/helper.sol", "one() {}");

    let (parsed, _, faults) = parse(&file_system, Mode::Normal);
    assert_eq!(parsed.files.len(), 1);
    assert!(
        faults
            .iter()
            .any(|fault| fault.kind.tag() == DriverFaultTag::MissingCrateRoot)
    );
}

#[test]
fn an_unreadable_folder_is_a_fault_and_the_walk_goes_on() {
    let mut file_system = crate_in_memory();
    file_system.unreadable_folder("<crate>/src/locked");

    let (parsed, _context, faults) = parse(&file_system, Mode::Normal);
    assert_eq!(parsed.files.len(), 4);
    assert_eq!(faults.len(), 1);
    assert!(matches!(faults[0].kind, DriverFaultKind::Io(_)));
}

#[test]
fn a_missing_crate_folder_is_two_faults_and_no_files() {
    let (parsed, _, faults) = parse(&MemoryFileSystem::new(), Mode::Normal);
    assert!(parsed.files.is_empty());
    assert_eq!(faults.len(), 2);
}

#[test]
fn a_file_that_cannot_be_registered_with_its_crate_is_a_fault_not_a_silent_skip() {
    let file_system = crate_in_memory();
    let mut compiler = Compiler::new(Mode::Normal);

    // a crate id the context does not know: registering the first file fails
    let parsed = crate::parse::parse_crate_with(
        &file_system,
        Path::new(ROOT),
        Mode::Normal,
        ast::CrateId::ERROR,
        &mut compiler.ast_context,
        &mut compiler.factory,
        &mut compiler.faults,
    );

    assert!(parsed.files().is_empty());
    let internal = compiler.faults.iter().any(|fault| {
        matches!(fault, CompileFault::Driver(fault) if fault.kind.tag() == DriverFaultTag::Internal)
    });
    assert!(internal, "{:?}", compiler.faults);
}
