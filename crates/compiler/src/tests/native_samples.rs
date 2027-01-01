//! The tests of the sample packages, each as an executable, with and without the optimization of LLVM.
//! `sol test` runs them in the interpreter only.

use std::path::Path;
use std::process::Command;

use llvm::Optimization;

use super::differential::native::directory;
use crate::{Compiler, Mode, Test};

/// Builds and runs every `#[test]` of `testSolang/<package>`, and names those that did not end as they should.
#[track_caller]
fn passes_natively(package: &str, optimization: Optimization) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testSolang")
        .join(package);
    let mut compiler = Compiler::new(Mode::Test);
    compiler.load_standard().expect("std");
    let krate = compiler
        .compile_crate(package, &folder)
        .expect("the sample");
    assert_eq!(compiler.error_count(), 0, "{:?}", compiler.faults());

    let tests = compiler.tests(krate);
    assert!(!tests.is_empty(), "`{package}` has no test");
    let failed: Vec<_> = tests
        .iter()
        .filter_map(|test| run(&mut compiler, krate, test, optimization))
        .collect();
    assert!(
        failed.is_empty(),
        "{optimization:?}:\n{}",
        failed.join("\n")
    );
}

/// Why the executable of `test` did not end as it should, if it did not.
fn run(
    compiler: &mut Compiler,
    krate: ast::CrateId,
    test: &Test,
    optimization: Optimization,
) -> Option<String> {
    let name = &test.name;
    if test.unsupported {
        return Some(format!("{name}: takes what cannot be handed out"));
    }
    // an executable is built of what is monomorphized from one function, here the test
    let concrete = compiler.monomorphize(krate, test.def);
    compiler.data.get_mut(krate)?.concrete = concrete;

    let directory = directory();
    // an `Fs` reaches real files here, and `tally` writes into a folder that the one in memory need not have
    let working = directory.join("working");
    std::fs::create_dir_all(working.join("out")).expect("a temporary directory");
    let executable = directory.join("test");
    match compiler.build_executable(krate, optimization, &executable) {
        Some(Ok(())) => {}
        Some(Err(error)) => return Some(format!("{name}: {error}")),
        None => return Some(format!("{name}: there is no program")),
    }
    let ran = Command::new(&executable)
        .current_dir(&working)
        .output()
        .expect("the executable runs");
    // an end by a signal has no code: that is a crash, not a panic
    let ended_well = ran
        .status
        .code()
        .is_some_and(|code| (code != 0) == test.expects_panic);
    if !ended_well {
        let errors = String::from_utf8_lossy(&ran.stderr);
        return Some(format!("{name}: {} {errors}", ran.status));
    }
    std::fs::remove_dir_all(&directory).ok();
    None
}

#[test]
fn the_tests_of_the_calc_sample_pass_natively() {
    passes_natively("sol", Optimization::None);
    passes_natively("sol", Optimization::Full);
}

#[test]
fn the_tests_of_tally_pass_natively() {
    passes_natively("tally", Optimization::None);
    passes_natively("tally", Optimization::Full);
}
