//! The project a file is in (PROJECT.md). Only what a check needs is read of `Sol.toml`: its faults are for
//! `sol check` to say.

use std::fs;
use std::path::{Path, PathBuf};

use compiler::Mode;

const MANIFEST: &str = "Sol.toml";

/// The folder of the nearest `Sol.toml` above `file`.
pub(crate) fn folder_of(file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|folder| folder.join(MANIFEST).is_file())
        .map(Path::to_path_buf)
}

/// The name of the crate, a stand-in when `Sol.toml` does not say it.
pub(crate) fn name_of(folder: &Path) -> String {
    let manifest = fs::read_to_string(folder.join(MANIFEST))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok());

    manifest
        .as_ref()
        .and_then(|table| table.get("info")?.get("name")?.as_str())
        .unwrap_or("project")
        .to_owned()
}

/// The file that faults without a place of their own are shown on.
pub(crate) fn root_file(folder: &Path) -> Option<PathBuf> {
    ["main.sol", "lib.sol", "main.gol", "lib.gol"]
        .iter()
        .map(|name| folder.join("src").join(name))
        .find(|path| path.is_file())
}

/// A test file is only read by a build of the tests (GRAMMAR 2.1).
pub(crate) fn mode_for(folder: &Path, file: &Path) -> Mode {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    if file.starts_with(folder.join("tests"))
        || name.starts_with("test_")
        || name.starts_with("bench_")
    {
        Mode::Test
    } else {
        Mode::Normal
    }
}
