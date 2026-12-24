//! The source of the crate `std`, embedded in the compiler. It is read through a [`MemoryFileSystem`] like any other
//! crate, so the walk and the parser do not know the difference.

use std::path::Path;

use crate::MemoryFileSystem;

/// The folder the embedded crate pretends to be in.
pub(crate) const STANDARD_FOLDER: &str = "<std>";

/// The name collect and resolve know the crate by.
pub(crate) const STANDARD_NAME: &str = "std";

const FILES: [(&str, &str); 21] = [
    ("src/lib.sol", include_str!("../standard/src/lib.sol")),
    (
        "src/prelude/prelude.sol",
        include_str!("../standard/src/prelude/prelude.sol"),
    ),
    (
        "src/ops/ops.sol",
        include_str!("../standard/src/ops/ops.sol"),
    ),
    (
        "src/cmp/cmp.sol",
        include_str!("../standard/src/cmp/cmp.sol"),
    ),
    (
        "src/collections/collections.sol",
        include_str!("../standard/src/collections/collections.sol"),
    ),
    (
        "src/env/env.sol",
        include_str!("../standard/src/env/env.sol"),
    ),
    (
        "src/error/error.sol",
        include_str!("../standard/src/error/error.sol"),
    ),
    (
        "src/ffi/ffi.sol",
        include_str!("../standard/src/ffi/ffi.sol"),
    ),
    (
        "src/fmt/fmt.sol",
        include_str!("../standard/src/fmt/fmt.sol"),
    ),
    ("src/fs/fs.sol", include_str!("../standard/src/fs/fs.sol")),
    (
        "src/http/http.sol",
        include_str!("../standard/src/http/http.sol"),
    ),
    ("src/io/io.sol", include_str!("../standard/src/io/io.sol")),
    (
        "src/iter/iter.sol",
        include_str!("../standard/src/iter/iter.sol"),
    ),
    (
        "src/json/json.sol",
        include_str!("../standard/src/json/json.sol"),
    ),
    (
        "src/marker/marker.sol",
        include_str!("../standard/src/marker/marker.sol"),
    ),
    (
        "src/mem/mem.sol",
        include_str!("../standard/src/mem/mem.sol"),
    ),
    (
        "src/option/option.sol",
        include_str!("../standard/src/option/option.sol"),
    ),
    (
        "src/panic/panic.sol",
        include_str!("../standard/src/panic/panic.sol"),
    ),
    (
        "src/ptr/ptr.sol",
        include_str!("../standard/src/ptr/ptr.sol"),
    ),
    (
        "src/str/str.sol",
        include_str!("../standard/src/str/str.sol"),
    ),
    (
        "src/time/time.sol",
        include_str!("../standard/src/time/time.sol"),
    ),
];

/// The paths (below the crate folder) of the embedded files, in the order of [`FILES`].
#[cfg(test)]
pub(crate) fn file_paths() -> Vec<&'static str> {
    FILES.iter().map(|(path, _)| *path).collect()
}

pub(crate) fn standard_file_system() -> MemoryFileSystem {
    let mut file_system = MemoryFileSystem::new();
    for (path, source) in FILES {
        file_system.file(Path::new(STANDARD_FOLDER).join(path), source);
    }
    file_system
}
