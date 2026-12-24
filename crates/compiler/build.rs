//! Writes the list of the files of the crate `std`, every `.sol` and `.gol` file under `standard/`, which
//! `standard.rs` embeds in the compiler.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn main() -> io::Result<()> {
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
