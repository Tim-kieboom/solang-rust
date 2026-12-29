mod common;

use common::{assert_fault, folder, manifest, program, sol, write};

/// `check` of a program whose `Sol.toml` is `text` gives the fault `name`.
#[track_caller]
fn fails(test: &str, text: &str, name: &str) -> String {
    let folder = program(test, "pub main() {}\n");
    write(&folder, "Sol.toml", text);
    let ran = sol(&folder, &["check"]);
    assert_fault(&ran, name);
    ran.errors
}

#[test]
fn without_a_manifest_there_is_no_project() {
    // the folder of the tests is inside this repository, which has no `Sol.toml` above its packages
    let ran = sol(&folder("no_manifest"), &["check"]);

    assert_fault(&ran, "MissingManifest");
    assert!(ran.errors.contains("sol init"), "{}", ran.errors);
}

#[test]
fn what_is_not_toml_is_invalid() {
    fails("not_toml", "[info\n", "InvalidManifest");
}

#[test]
fn every_key_of_info_is_required() {
    for key in ["name", "kind", "version", "edition"] {
        let text: String = manifest("app", "bin")
            .lines()
            .filter(|line| !line.starts_with(key))
            .map(|line| format!("{line}\n"))
            .collect();
        let errors = fails(&format!("without_{key}"), &text, "InvalidManifest");
        assert!(errors.contains(key), "{errors}");
    }
}

#[test]
fn a_value_of_the_wrong_shape_is_invalid() {
    let base = manifest("app", "bin");
    for (test, from, to) in [
        ("version_number", "\"0.1.0\"", "1"),
        ("version_short", "\"0.1.0\"", "\"0.1\""),
        ("kind_other", "\"bin\"", "\"dll\""),
    ] {
        fails(test, &base.replace(from, to), "InvalidManifest");
    }
}

#[test]
fn an_unknown_key_names_the_closest_and_its_line() {
    let text = format!("{}editon = \"2026\"\n", manifest("app", "bin"));
    let errors = fails("unknown_key", &text, "UnknownManifestKey");

    assert!(errors.contains("`edition`"), "{errors}");
    assert!(errors.contains("Sol.toml:6:1"), "{errors}");
}

#[test]
fn an_unknown_table_is_unknown() {
    let text = format!("{}[dependecies]\n", manifest("app", "bin"));
    fails("unknown_table", &text, "UnknownManifestKey");
}

#[test]
fn a_key_that_is_not_built_is_unsupported() {
    let base = manifest("app", "bin");
    for (test, more) in [
        ("level", "level = \"careful\"\n"),
        (
            "a_dependency",
            "[dependencies]\nother = { path = \"../other\" }\n",
        ),
        ("wrapping", "[profile.release]\noverflow = \"wrap\"\n"),
        ("lto", "[profile.release]\nlto = true\n"),
        ("threads", "[runtime]\nthreads = 4\n"),
    ] {
        fails(test, &format!("{base}{more}"), "UnsupportedManifestKey");
    }
}

#[test]
fn what_sol_does_anyway_may_be_asked_for() {
    let folder = program("asks_nothing", "pub main() {}\n");
    let text = format!(
        "{}[dependencies]\n[profile.release]\noverflow = \"panic\"\n",
        manifest("app", "bin")
    );
    write(&folder, "Sol.toml", &text);

    let ran = sol(&folder, &["check"]);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
}

#[test]
fn a_name_is_one_a_crate_can_have() {
    let errors = fails("dashed", &manifest("my-app", "bin"), "BadCrateName");
    assert!(errors.contains("`myApp`"), "{errors}");
    for (test, name) in [
        ("keyword", "for"),
        ("std", "std"),
        ("digit", "1st"),
        ("spaced", "a b"),
    ] {
        fails(test, &manifest(name, "bin"), "BadCrateName");
    }
}

#[test]
fn a_kind_needs_its_file() {
    fails("lib_without_lib", &manifest("app", "lib"), "KindMismatch");
}

#[test]
fn another_edition_is_unsupported() {
    let text = manifest("app", "bin").replace("\"2026\"", "\"2030\"");
    fails("edition", &text, "UnsupportedEdition");
}

#[test]
fn the_manifests_of_the_samples_pass() {
    let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testSolang");
    for package in std::fs::read_dir(samples).expect("samples") {
        let package = package.expect("a package").path();
        if !package.join("Sol.toml").is_file() {
            continue;
        }
        // the sources may have faults; only the manifest is asked about
        let ran = sol(&package, &["check"]);
        assert!(!ran.errors.contains("Sol.toml"), "{}", ran.errors);
    }
}
