//! The source of the crate `std`, embedded in the compiler. It is read through a [`MemoryFileSystem`] like any other
//! crate, so the walk and the parser do not know the difference.

use std::path::Path;

use crate::MemoryFileSystem;

/// The folder the embedded crate pretends to be in.
pub(crate) const STANDARD_FOLDER: &str = "<std>";

/// The name collect and resolve know the crate by.
pub(crate) const STANDARD_NAME: &str = "std";

/// Every source file of `std` with its path below the crate folder, written by `build.rs`.
const FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/standard_files.rs"));

/// The paths (below the crate folder) of the embedded files, in the order of [`FILES`].
#[cfg(test)]
pub(crate) fn file_paths() -> Vec<&'static str> {
    FILES.iter().map(|(path, _)| *path).collect()
}

pub(crate) fn standard_file_system() -> MemoryFileSystem {
    let mut file_system = MemoryFileSystem::new();
    for &(path, source) in FILES {
        file_system.file(Path::new(STANDARD_FOLDER).join(path), source);
    }
    file_system
}
