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
