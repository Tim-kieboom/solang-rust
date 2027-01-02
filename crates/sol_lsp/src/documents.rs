//! The open documents, laid over the disk: the compiler reads what is in the editor, saved or not.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use compiler::{DiskFileSystem, Entry, EntryKind, FileSystem};

/// A document that is open in the editor.
pub(crate) struct Document {
    /// as the editor wrote it: diagnostics are published under the same name
    pub(crate) uri: String,
    pub(crate) text: String,
}

#[derive(Default)]
pub(crate) struct Documents {
    open: BTreeMap<PathBuf, Document>,
}

impl Documents {
    pub(crate) fn insert(&mut self, path: PathBuf, uri: String, text: String) {
        self.open.insert(path, Document { uri, text });
    }

    pub(crate) fn remove(&mut self, path: &Path) {
        self.open.remove(path);
    }

    pub(crate) fn get(&self, path: &Path) -> Option<&Document> {
        self.open.get(path)
    }

    /// The paths of the open documents in `folder`.
    pub(crate) fn inside<'a>(&'a self, folder: &'a Path) -> impl Iterator<Item = &'a PathBuf> {
        self.open
            .keys()
            .filter(move |path| path.starts_with(folder))
    }
}

/// `path` the way the compiler names it, also for a file that is not saved yet.
pub(crate) fn full_path(path: &Path) -> PathBuf {
    if let Ok(full) = path.canonicalize() {
        return full;
    }
    match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) => full_path(folder).join(name),
        _ => path.to_path_buf(),
    }
}

impl FileSystem for Documents {
    fn list(&self, folder: &Path) -> io::Result<Vec<Entry>> {
        let mut entries = DiskFileSystem.list(folder)?;
        let unsaved: Vec<Entry> = self
            .open
            .keys()
            .filter(|path| path.parent() == Some(folder))
            .filter(|path| entries.iter().all(|entry| entry.path != **path))
            .map(|path| Entry {
                path: path.clone(),
                kind: EntryKind::File,
            })
            .collect();

        entries.extend(unsaved);
        Ok(entries)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match self.open.get(path) {
            Some(document) => Ok(document.text.clone().into_bytes()),
            None => DiskFileSystem.read(path),
        }
    }

    fn is_folder(&self, path: &Path) -> bool {
        DiskFileSystem.is_folder(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        if self.open.contains_key(path) {
            return Ok(path.to_path_buf());
        }
        DiskFileSystem.canonicalize(path)
    }
}
