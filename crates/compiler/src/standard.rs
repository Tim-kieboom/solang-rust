//! The source of the crate `std`, embedded in the compiler. It is read through a [`MemoryFileSystem`] like any other
//! crate, so the walk and the parser do not know the difference.

use std::path::Path;

use crate::MemoryFileSystem;

/// The folder the embedded crate pretends to be in.
pub(crate) const STANDARD_FOLDER: &str = "<std>";

/// The name collect and resolve know the crate by.
pub(crate) const STANDARD_NAME: &str = "std";

const FILES: [(&str, &str); 2] = [
    ("src/lib.sol", include_str!("../standard/src/lib.sol")),
    (
        "src/prelude/prelude.sol",
        include_str!("../standard/src/prelude/prelude.sol"),
    ),
];

pub(crate) fn standard_file_system() -> MemoryFileSystem {
    let mut file_system = MemoryFileSystem::new();
    for (path, source) in FILES {
        file_system.file(Path::new(STANDARD_FOLDER).join(path), source);
    }
    file_system
}
