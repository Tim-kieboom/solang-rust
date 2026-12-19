//! Where the source files of a crate come from.
//!
//! The walk of [`crate::discover`] and [`crate::parse_crate_with`] only ask a [`FileSystem`] for the entries of a
//! folder and the bytes of a file, so the same rules (sorted order, skipped folders, test files) apply to a real
//! folder, to the prelude that is embedded in the compiler and to a crate built in memory by a test.

mod disk;
mod memory;

use std::{
    io,
    path::{Path, PathBuf},
};

pub use disk::DiskFileSystem;
pub use memory::MemoryFileSystem;

/// What an entry of a folder is. Anything else (a socket, a device) is not listed at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
    /// A symbolic link. The walk never follows one.
    Link,
}

/// One entry of a folder: its full path (the folder joined with its name) and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: EntryKind,
}

pub trait FileSystem {
    /// The entries of `folder`, in no particular order.
    fn list(&self, folder: &Path) -> io::Result<Vec<Entry>>;

    /// The content of the file at `path`.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// `path` is a folder (a link to a folder counts, as it does on disk).
    fn is_folder(&self, path: &Path) -> bool;

    /// The one path that names the file, the way the diagnostics show it. Fails when the file does not exist.
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;
}
