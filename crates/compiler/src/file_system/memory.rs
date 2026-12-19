use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

use super::{Entry, EntryKind, FileSystem};

#[derive(Debug, Clone)]
enum Node {
    File(Vec<u8>),
    Folder,
    Link,
    /// A folder that exists but cannot be listed.
    UnreadableFolder,
}

/// A tree of files that only exists in memory: the prelude embedded in the compiler, and the crates of the tests.
///
/// Paths are virtual and written in full (`<prelude>/src/io.sol`); adding a file adds the folders in front of it.
#[derive(Debug, Clone, Default)]
pub struct MemoryFileSystem {
    nodes: BTreeMap<PathBuf, Node>,
}

impl MemoryFileSystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn file(&mut self, path: impl AsRef<Path>, content: impl AsRef<[u8]>) -> &mut Self {
        self.insert(path.as_ref(), Node::File(content.as_ref().to_vec()))
    }

    pub fn folder(&mut self, path: impl AsRef<Path>) -> &mut Self {
        self.insert(path.as_ref(), Node::Folder)
    }

    /// A symbolic link: it is listed as [`EntryKind::Link`] and has no content.
    pub fn link(&mut self, path: impl AsRef<Path>) -> &mut Self {
        self.insert(path.as_ref(), Node::Link)
    }

    /// A folder whose listing fails, like a folder without permission on disk.
    pub fn unreadable_folder(&mut self, path: impl AsRef<Path>) -> &mut Self {
        self.insert(path.as_ref(), Node::UnreadableFolder)
    }

    fn insert(&mut self, path: &Path, node: Node) -> &mut Self {
        for ancestor in path.ancestors().skip(1) {
            if ancestor.as_os_str().is_empty() {
                break;
            }
            self.nodes
                .entry(ancestor.to_path_buf())
                .or_insert(Node::Folder);
        }
        self.nodes.insert(path.to_path_buf(), node);
        self
    }

    fn not_found(path: &Path) -> io::Error {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("no such file or folder: {}", path.display()),
        )
    }
}

impl FileSystem for MemoryFileSystem {
    fn list(&self, folder: &Path) -> io::Result<Vec<Entry>> {
        match self.nodes.get(folder) {
            Some(Node::Folder) => {}
            Some(Node::UnreadableFolder) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("permission denied: {}", folder.display()),
                ));
            }
            Some(Node::File(_) | Node::Link) => {
                return Err(io::Error::new(
                    io::ErrorKind::NotADirectory,
                    format!("not a folder: {}", folder.display()),
                ));
            }
            None => return Err(Self::not_found(folder)),
        }

        let entries = self
            .nodes
            .iter()
            .filter(|(path, _)| path.parent() == Some(folder))
            .map(|(path, node)| Entry {
                path: path.clone(),
                kind: match node {
                    Node::File(_) => EntryKind::File,
                    Node::Folder | Node::UnreadableFolder => EntryKind::Folder,
                    Node::Link => EntryKind::Link,
                },
            })
            .collect();
        Ok(entries)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match self.nodes.get(path) {
            Some(Node::File(content)) => Ok(content.clone()),
            Some(_) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("not a file: {}", path.display()),
            )),
            None => Err(Self::not_found(path)),
        }
    }

    fn is_folder(&self, path: &Path) -> bool {
        matches!(
            self.nodes.get(path),
            Some(Node::Folder | Node::UnreadableFolder)
        )
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        if self.nodes.contains_key(path) {
            Ok(path.to_path_buf())
        } else {
            Err(Self::not_found(path))
        }
    }
}
