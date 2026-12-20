//! The front door of the compiler: it finds the source files of a crate, parses all of them, collects the
//! definitions and checks the imports.
//!
//! The layout of a crate is fixed (GRAMMAR 2.1): a crate folder holds `src/` and, next to it, `tests/`. Every
//! folder under them is a package, and every `.sol` file in a folder belongs to that package. `src/` is the
//! root package and needs a `main.sol` or a `lib.sol`.

mod collect;
mod discover;
mod fault;
mod file_system;
mod parse;
mod resolve;
#[cfg(test)]
mod tests;

pub use collect::collect_parsed;
pub use discover::{Mode, SourceFile};
pub use file_system::{DiskFileSystem, Entry, EntryKind, FileSystem, MemoryFileSystem};
pub use fault::{CompileFault, DriverFault, DriverFaultKind, compile_faults};
pub use parse::{ParsedCrate, ParsedFile, parse_crate, parse_crate_with};
pub use resolve::{attach_members, check_imports};
// the registry of the crates a compilation knows, so that a caller does not need the `resolve` crate for it
pub use ::resolve::Crates;
pub use ::resolve::visualize::imports_to_code;
