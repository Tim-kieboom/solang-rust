//! Capabilities (GRAMMAR 11).

use super::const_statements::gives;

#[test]
fn only_std_marks_a_type_a_capability() {
    gives(
        "#[capability(fs)]\nstruct Files(id uint)",
        &["CapabilityAttribute"],
    );
}

#[test]
fn a_capability_cannot_be_made() {
    gives("import std.fs.Fs\nf() Fs => Fs(files: 0)", &["PrivateItem"]);
}

#[test]
fn an_environment_cannot_be_made() {
    gives(
        "import std.env.Env\nf() Env => Env(vars: 0)",
        &["PrivateItem"],
    );
}

#[test]
fn a_process_cannot_be_made() {
    gives(
        "import std.process.Process\nf() Process => Process(processes: 0)",
        &["PrivateItem"],
    );
}

#[test]
fn the_environment_is_not_ambient() {
    let (compiler, _) = super::printing::compiled("import std.env.var");

    assert!(format!("{:?}", compiler.faults()).contains("UnknownItem"));
}

#[test]
fn main_takes_the_system_and_no_single_capability() {
    let faults = |source: &str| {
        let (compiler, _) = super::printing::compiled(source);
        format!("{:?}", compiler.faults())
    };
    assert!(!faults("pub main(sys System) {}").contains("BadMainSignature"));
    assert!(faults("import std.fs.Fs\npub main(fs Fs) {}").contains("BadMainSignature"));
}

const RUNS: &str = "import std.process.Command\n\nrun(sys &System) {\n    command := Command(program: \"true\".copy, args: [dyn]str.())\n    _ := sys.process.run(&command)\n}\n\n";

#[test]
fn a_test_that_takes_a_process_asks_for_the_real_one() {
    gives(
        "import std.process.Process\n\n#[test]\nstarts(process Process) {}",
        &["NoTestBackend"],
    );
    gives(
        "import std.process.Process\n\n#[test]\n#[real(process)]\nstarts(process Process) {}",
        &[],
    );
}

#[test]
fn a_test_that_uses_the_process_of_its_system_asks_for_the_real_one() {
    let test = "#[test]\nstarts(sys System) {\n    other := &sys.process\n}\n";

    gives(test, &["NoTestBackend"]);
    gives(&format!("#[real(fs)]\n{test}"), &["NoTestBackend"]);
    gives(&format!("#[real(process)]\n{test}"), &[]);
}

#[test]
fn only_a_test_asks_for_a_backend() {
    gives(RUNS, &[]);
    gives("#[test]\nidle(sys System) {\n    files := &sys.fs\n}", &[]);
}
