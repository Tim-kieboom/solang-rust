use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{Entry, EntryKind, FileSystem};

/// The real files of the machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct DiskFileSystem;

impl FileSystem for DiskFileSystem {
    fn list(&self, folder: &Path) -> io::Result<Vec<Entry>> {
        let mut entries = vec![];
        for entry in fs::read_dir(folder)? {
            // one entry that cannot be read (removed meanwhile, no permission) is not the whole folder
            let Ok(entry) = entry else {
                continue;
            };
            let Ok(file_type) = entry.file_type() else {
                continue;
            };

            let kind = if file_type.is_symlink() {
                EntryKind::Link
            } else if file_type.is_dir() {
                EntryKind::Folder
            } else if file_type.is_file() {
                EntryKind::File
            } else {
                continue;
            };

            entries.push(Entry {
                path: entry.path(),
                kind,
            });
        }
        Ok(entries)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn is_folder(&self, path: &Path) -> bool {
        // a link to a folder is not a folder: links are never followed (see `discover`)
        fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        path.canonicalize()
    }
}
