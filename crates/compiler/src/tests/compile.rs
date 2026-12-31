//! `compile_crate`: every crate, `std` included, goes through the same steps and keeps its results in one place.

use crate::{CompileFault, Compiler, DriverFaultTag, MemoryFileSystem, Mode};

fn memory(files: &[(&str, &str)]) -> MemoryFileSystem {
    let mut file_system = MemoryFileSystem::new();
    for (path, text) in files {
        file_system.file(format!("<crate>/{path}"), *text);
    }
    file_system
}

#[test]
fn a_compiled_crate_has_its_def_map_its_files_and_what_it_attached() {
    let mut compiler = Compiler::new(Mode::Normal);
    let file_system = memory(&[("src/main.sol", "pub main() {}\nhelper() {}")]);

    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");

    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
    let map = compiler.crates().get(krate).expect("registered");
    assert_eq!(map.krate(), krate);
    let data = compiler.crate_data(krate).expect("data");
    assert_eq!(data.parsed().krate(), krate);
    assert_eq!(data.parsed().files().len(), 1);
    assert!(compiler.attached(krate).is_some());
}

#[test]
fn two_crates_get_two_ids_and_neither_is_the_root_of_the_context() {
    let mut compiler = Compiler::new(Mode::Normal);
    let first = compiler
        .compile_crate_with("one", "<crate>", &memory(&[("src/main.sol", "a() {}")]))
        .expect("compiles");
    let second = compiler
        .compile_crate_with("two", "<crate>", &memory(&[("src/main.sol", "b() {}")]))
        .expect("compiles");

    assert_ne!(first, second);
    assert_ne!(first, compiler.ast_context().root());
    assert_eq!(
        &**compiler.crates().get(first).expect("one").crate_name(),
        "one"
    );
    assert_eq!(
        &**compiler.crates().get(second).expect("two").crate_name(),
        "two"
    );
    assert!(compiler.crate_data(first).is_some() && compiler.crate_data(second).is_some());
}

#[test]
fn a_second_crate_of_one_name_is_refused_before_it_is_parsed() {
    let mut compiler = Compiler::new(Mode::Normal);
    let file_system = memory(&[("src/main.sol", "a() {}")]);
    let first = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    let faults_before = compiler.faults().len();

    let second = compiler.compile_crate_with("app", "<crate>", &file_system);

    assert!(matches!(second, Err(CompileFault::Resolve(_))));
    // nothing was parsed for the refused one, which would have added its files and faults
    assert_eq!(compiler.faults().len(), faults_before);
    let named = compiler.crates().by_name("app").map(|map| map.krate());
    assert_eq!(named, Some(first));
    assert!(compiler.crate_data(first).is_some());
}

#[test]
fn a_crate_without_a_root_file_is_still_compiled_and_reports_it() {
    let mut compiler = Compiler::new(Mode::Normal);
    let file_system = memory(&[("src/other.sol", "a() {}")]);

    let krate = compiler.compile_crate_with("app", "<crate>", &file_system);

    assert!(krate.is_ok());
    let missing = compiler.faults().iter().any(|fault| {
        matches!(fault, CompileFault::Driver(fault) if fault.kind.tag() == DriverFaultTag::MissingCrateRoot)
    });
    assert!(missing, "{:?}", compiler.faults());
}

/// Each stage that ran has a time, and the total is theirs together.
#[test]
fn the_stages_are_timed() {
    let (compiler, _) = super::printing::compiled("pub main() {}");
    let timings = compiler.timings();
    for (stage, took) in timings.stages() {
        if matches!(stage, crate::Stage::Parse | crate::Stage::TypeCheck) {
            assert!(!took.is_zero(), "{}", stage.name());
        }
    }
    assert_eq!(
        timings.total(),
        timings.stages().map(|(_, took)| took).sum()
    );
}
