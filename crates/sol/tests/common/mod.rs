//! What the tests of the command share: a folder of their own and the binary, started in it.

// every test file is a crate of its own and uses a part of this
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// An empty folder for the test called `name`.
pub fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

pub fn write(folder: &Path, path: &str, text: &str) {
    let path = folder.join(path);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
    std::fs::write(path, text).expect("written");
}

pub fn manifest(name: &str, kind: &str) -> String {
    format!(
        "[info]\nname = \"{name}\"\nkind = \"{kind}\"\nversion = \"0.1.0\"\nedition = \"2026\"\n"
    )
}

/// A program called `app` whose `src/main.sol` is `main`.
pub fn program(name: &str, main: &str) -> PathBuf {
    let folder = folder(name);
    write(&folder, "Sol.toml", &manifest("app", "bin"));
    write(&folder, "src/main.sol", main);
    folder
}

pub struct Ran {
    pub status: Option<i32>,
    pub output: String,
    pub errors: String,
}

/// Runs `sol` in `folder`, without colour from the environment.
pub fn sol(folder: &Path, arguments: &[&str]) -> Ran {
    ran(Command::new(env!("CARGO_BIN_EXE_sol"))
        .args(arguments)
        .current_dir(folder)
        .env_remove("NO_COLOR"))
}

pub fn ran(command: &mut Command) -> Ran {
    let Output {
        status,
        stdout,
        stderr,
    } = command.output().expect("it runs");
    Ran {
        status: status.code(),
        output: String::from_utf8_lossy(&stdout).into_owned(),
        errors: String::from_utf8_lossy(&stderr).into_owned(),
    }
}

/// The run ended with `status`, and the error stream names the fault `name`.
#[track_caller]
pub fn assert_fault(ran: &Ran, name: &str) {
    assert_eq!(ran.status, Some(1), "{}", ran.errors);
    assert!(ran.errors.contains(&format!("[{name}]")), "{}", ran.errors);
}
