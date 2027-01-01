//! Writes the list of the files of the crate `std`, every `.sol` and `.gol` file under `standard/`, which
//! `standard.rs` embeds in the compiler. With the `llvm` feature it also compiles the runtime in C that every
//! executable is linked with, once, so that a build only links it (`executable.rs`).

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

fn main() -> io::Result<()> {
    if env::var_os("CARGO_FEATURE_LLVM").is_some() {
        runtime()?;
    }
    // cargo looks through a folder that is named here, so an added or removed file runs this again
    println!("cargo::rerun-if-changed=standard");

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("standard");
    let mut files = Vec::new();
    find(&base, &mut files)?;
    // the order the files are loaded in does not depend on that of the folder
    files.sort();

    let mut list = String::from("&[\n");
    for path in files {
        let below = path.strip_prefix(&base).unwrap_or(&path);
        let below = below.to_string_lossy().replace('\\', "/");
        list.push_str(&format!("    ({below:?}, include_str!({path:?})),\n"));
    }
    list.push_str("]\n");

    let out = env::var_os("OUT_DIR").ok_or(io::ErrorKind::NotFound)?;
    fs::write(Path::new(&out).join("standard_files.rs"), list)
}

/// Compiles the runtime with the C compiler that links, `cc` or what `CC` names.
fn runtime() -> io::Result<()> {
    println!("cargo::rerun-if-env-changed=CC");
    compile("files")?;
    compile("env")?;
    compile("process")?;
    compile("hash")
}

/// Compiles `runtime/<name>.c` to `<name>.o`.
fn compile(name: &str) -> io::Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../sol_mir/llvm/runtime")
        .join(format!("{name}.c"));
    println!("cargo::rerun-if-changed={}", source.display());
    let out = env::var_os("OUT_DIR").ok_or(io::ErrorKind::NotFound)?;
    let compiler = env::var_os("CC").filter(|it| !it.is_empty());
    let compiler = compiler.unwrap_or_else(|| "cc".into());
    let compiled = Command::new(&compiler)
        .arg("-c")
        .arg(&source)
        .arg("-o")
        .arg(Path::new(&out).join(format!("{name}.o")))
        .status()?;
    if !compiled.success() {
        return Err(io::Error::other(format!(
            "{} did not compile {}",
            compiler.display(),
            source.display()
        )));
    }
    Ok(())
}

fn find(folder: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            find(&path, found)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == "sol" || extension == "gol")
        {
            found.push(path);
        }
    }
    Ok(())
}
