//! `run`, `build` and `clean`.

mod common;

use common::{folder, manifest, program, sol, write};

/// `main` divides by zero where the compiler cannot see it.
const PANICS: &str =
    "pub main() {\n    println(\"before\")\n    mut x := 255u8\n    x += 1\n    println(x)\n}\n";

#[test]
fn interpreted_output_is_that_of_the_program_alone() {
    let folder = program("interpret", "pub main() { println(\"hello\") }\n");

    let ran = sol(&folder, &["run", "--interpret"]);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert_eq!(ran.output, "hello\n");
}

#[test]
fn an_interpreted_panic_is_status_101() {
    let folder = program("interpret_panic", PANICS);

    let ran = sol(&folder, &["run", "--interpret"]);

    assert_eq!(ran.status, Some(101), "{}", ran.errors);
    assert_eq!(ran.output, "before\n");
}

#[test]
fn the_interpreter_takes_no_arguments() {
    let folder = program("interpret_arguments", "pub main() {}\n");

    let ran = sol(&folder, &["run", "--interpret", "--", "one"]);

    assert_eq!(ran.status, Some(1), "{}", ran.errors);
}

#[test]
fn an_interpreted_program_has_no_arguments() {
    let folder = program(
        "interpret_no_arguments",
        "import std.env.args\npub main() { println(args().len()) }\n",
    );

    let ran = sol(&folder, &["run", "--interpret"]);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert_eq!(ran.output, "0\n");
}

#[test]
fn a_program_with_a_fault_does_not_run() {
    let folder = program("interpret_fault", "pub main() { x := missing }\n");

    let ran = sol(&folder, &["run", "--interpret"]);

    assert_eq!(ran.status, Some(1));
    assert_eq!(ran.output, "");
}

#[test]
fn a_library_does_not_run() {
    let folder = folder("run_library");
    write(&folder, "Sol.toml", &manifest("lib", "lib"));
    write(&folder, "src/lib.sol", "pub one() int => 1\n");

    let ran = sol(&folder, &["run"]);

    assert_eq!(ran.status, Some(1));
    assert!(ran.errors.contains("`kind`"), "{}", ran.errors);
}

#[test]
fn clean_removes_the_target_of_the_project() {
    let folder = program("clean", "pub main() {}\n");
    write(&folder, "target/debug/app", "old");

    let ran = sol(&folder.join("src"), &["clean"]);

    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert!(!folder.join("target").exists());
    assert!(folder.join("src/main.sol").is_file());
    assert_eq!(sol(&folder, &["clean"]).status, Some(0));
}

#[cfg(not(feature = "llvm"))]
#[test]
fn without_llvm_there_is_no_build_and_run_interprets() {
    let folder = program("no_llvm", "pub main() { println(\"hello\") }\n");

    let built = sol(&folder, &["build"]);
    let ran = sol(&folder, &["run"]);

    assert_eq!(built.status, Some(1));
    assert!(built.errors.contains("--features llvm"), "{}", built.errors);
    assert_eq!(ran.status, Some(0), "{}", ran.errors);
    assert_eq!(ran.output, "hello\n");
    assert_eq!(ran.errors.lines().count(), 1, "{}", ran.errors);
}

#[cfg(feature = "llvm")]
mod built {
    use super::*;
    use crate::common::ran;
    use std::process::Command;

    #[test]
    fn build_makes_the_executable_of_each_profile() {
        let folder = program("build", "pub main() { println(\"hello\") }\n");

        for (arguments, path) in [
            (&["build"][..], "target/debug/app"),
            (&["build", "--release"], "target/release/app"),
        ] {
            let built = sol(&folder, arguments);
            assert_eq!(built.status, Some(0), "{}", built.errors);
            assert_eq!(built.output, "");
            assert!(
                built.errors.contains(&format!("built {path}")),
                "{}",
                built.errors
            );
            assert_eq!(ran(&mut Command::new(folder.join(path))).output, "hello\n");
        }
    }

    #[test]
    fn run_starts_the_executable_and_gives_its_status() {
        let folder = program("run_built", PANICS);

        let ran = sol(&folder, &["run", "--", "one", "--release"]);

        assert_eq!(ran.status, Some(101), "{}", ran.errors);
        assert_eq!(ran.output, "before\n");
        assert!(folder.join("target/debug/app").is_file());
    }

    #[test]
    fn the_program_reads_its_arguments_after_its_name() {
        let folder = program(
            "run_arguments",
            "import std.env.args\npub main() {\n    given := args()\n    println(given.len())\n    for index in 1..given.len() {\n        println(&given[index])\n    }\n}\n",
        );

        let ran = sol(
            &folder,
            &["run", "--", "one", "--release", "tw\u{f6} words", ""],
        );

        assert_eq!(ran.status, Some(0), "{}", ran.errors);
        assert_eq!(ran.output, "5\none\n--release\ntw\u{f6} words\n\n");
    }

    #[test]
    fn an_argument_that_is_not_utf_8_panics() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

        let folder = program(
            "run_bad_argument",
            "import std.env.args\npub main() { println(args().len()) }\n",
        );
        assert_eq!(sol(&folder, &["build"]).status, Some(0));

        for bytes in [
            &b"\xff"[..],
            b"\xc3",
            b"\xc0\xaf",
            b"\xed\xa0\x80",
            b"\xf4\x90\x80\x80",
        ] {
            let ran =
                ran(Command::new(folder.join("target/debug/app")).arg(OsStr::from_bytes(bytes)));
            assert_eq!(ran.status, Some(101), "{bytes:?}: {}", ran.errors);
        }
    }

    #[test]
    fn a_signal_is_128_and_its_number() {
        let folder = program(
            "run_signal",
            "extern \"C\" (\n    abort()\n)\npub main() { unsafe { abort() } }\n",
        );

        let ran = sol(&folder, &["run"]);

        assert_eq!(ran.status, Some(128 + 6), "{}", ran.errors);
    }

    #[test]
    fn a_library_is_checked_and_not_linked() {
        let folder = folder("build_library");
        write(&folder, "Sol.toml", &manifest("lib", "lib"));
        write(&folder, "src/lib.sol", "pub one() int => 1\n");

        let built = sol(&folder, &["build"]);

        assert_eq!(built.status, Some(0), "{}", built.errors);
        assert!(built.errors.contains("nothing to link"), "{}", built.errors);
        assert!(!folder.join("target").exists());
    }

    #[test]
    fn the_linker_is_what_cc_names() {
        let folder = program("build_cc", "pub main() {}\n");

        let built = ran(Command::new(env!("CARGO_BIN_EXE_sol"))
            .arg("build")
            .env("CC", "no-such-linker")
            .current_dir(&folder));

        assert_eq!(built.status, Some(1));
        assert!(built.errors.contains("no-such-linker"), "{}", built.errors);
    }
}
