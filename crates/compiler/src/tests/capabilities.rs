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
fn main_takes_the_system_and_no_single_capability() {
    let faults = |source: &str| {
        let (compiler, _) = super::printing::compiled(source);
        format!("{:?}", compiler.faults())
    };
    assert!(!faults("pub main(sys System) {}").contains("BadMainSignature"));
    assert!(faults("import std.fs.Fs\npub main(fs Fs) {}").contains("BadMainSignature"));
}
