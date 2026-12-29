mod common;

use common::{assert_fault, folder, manifest, program, sol, write};

#[test]
fn a_program_without_faults_passes_and_nothing_is_built() {
    let folder = program("check_passes", "pub main() { println(\"hello\") }\n");

    let ran = sol(&folder, &["check"]);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert_eq!(ran.output, "");
    assert!(!folder.join("target").exists());
}

#[test]
fn a_fault_goes_to_the_error_stream_with_its_place() {
    let folder = program("check_fails", "pub main() {\n    x := missing\n}\n");

    let ran = sol(&folder, &["check"]);

    assert_eq!(ran.status, Some(1));
    assert_eq!(ran.output, "");
    assert!(ran.errors.contains("src/main.sol:2"), "{}", ran.errors);
    assert!(
        !ran.errors.contains('\u{1b}'),
        "no colour in a pipe: {}",
        ran.errors
    );
}

#[test]
fn colour_is_on_when_it_is_asked_for() {
    let folder = program("check_colour", "pub main() {\n    x := missing\n}\n");

    let ran = sol(&folder, &["check", "--color", "always"]);

    assert!(ran.errors.contains('\u{1b}'), "{}", ran.errors);
}

#[test]
fn it_works_from_a_subfolder_and_from_elsewhere() {
    let folder = program("check_from_below", "pub main() {}\n");
    std::fs::create_dir_all(folder.join("src/deeper")).expect("a folder");

    let below = sol(&folder.join("src/deeper"), &["check"]);
    let elsewhere = sol(
        &common::folder("check_elsewhere"),
        &["check", "--project", folder.to_str().expect("utf-8")],
    );

    assert_eq!(below.status, Some(0), "{}", below.errors);
    assert_eq!(elsewhere.status, Some(0), "{}", elsewhere.errors);
}

#[test]
fn a_library_is_checked() {
    let folder = folder("check_library");
    write(&folder, "Sol.toml", &manifest("lib", "lib"));
    write(&folder, "src/lib.sol", "pub one() int => 1\n");

    let ran = sol(&folder, &["check"]);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
}

#[test]
fn a_program_needs_a_public_main() {
    let folder = program("check_no_main", "helper() {}\n");

    assert_fault(&sol(&folder, &["check"]), "MissingMain");
}

#[test]
fn tests_are_read_only_when_asked() {
    let folder = program("check_tests", "pub main() {}\n");
    write(&folder, "tests/first.sol", "broken() { x := missing }\n");

    assert_eq!(sol(&folder, &["check"]).status, Some(0));
    assert_eq!(sol(&folder, &["check", "--tests"]).status, Some(1));
}
