//! The sources of `std` as files an editor can open. They are embedded in the compiler, so they are written out
//! once, into a folder named after what is in them, and the files cannot be written to.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use compiler::{STANDARD_FOLDER, standard_sources};

pub(crate) struct StdCache {
    folder: Option<PathBuf>,
}

impl StdCache {
    /// In the cache folder of the user; none when the system names no such folder.
    pub(crate) fn of_user() -> Self {
        let base = env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".cache")))
            .or_else(|| env::var_os("LOCALAPPDATA").map(PathBuf::from));
        Self {
            folder: base.map(|base| versioned(&base.join("sol-lsp"))),
        }
    }

    pub(crate) fn in_folder(folder: &Path) -> Self {
        Self {
            folder: Some(versioned(folder)),
        }
    }

    /// The file on disk of `path`, a file of `std` as the compiler names it. Writes the cache when it is not there.
    pub(crate) fn file_of(&self, path: &Path) -> Option<PathBuf> {
        let below = path.strip_prefix(STANDARD_FOLDER).ok()?;
        let folder = self.folder.as_ref()?;
        if !folder.is_dir()
            && let Err(error) = write(folder)
        {
            eprintln!(
                "sol-lsp: cannot write `std` to {}: {error}",
                folder.display()
            );
            return None;
        }
        Some(folder.join(below)).filter(|file| file.is_file())
    }

    /// How the compiler names `file`, when it is one of the cache.
    pub(crate) fn name_of(&self, file: &Path) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        // the editor names the file without the links on the way to it
        let folder = folder.canonicalize().ok()?;
        let below = file.strip_prefix(folder).ok()?;
        Some(Path::new(STANDARD_FOLDER).join(below))
    }
}

/// A folder of its own for each `std`, so that the files are always those of the compiler that answers.
fn versioned(base: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    standard_sources().hash(&mut hasher);
    base.join(format!("std-{:016x}", hasher.finish()))
}

/// Writes everything beside `folder` and then names it so: a folder that is there is a whole one.
fn write(folder: &Path) -> io::Result<()> {
    let part = folder.with_extension(format!("part{}", std::process::id()));
    for (path, text) in standard_sources() {
        let file = part.join(path);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&file, text)?;
        let mut permissions = fs::metadata(&file)?.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions)?;
    }
    match fs::rename(&part, folder) {
        // another server was first
        Err(_) if folder.is_dir() => fs::remove_dir_all(&part),
        renamed => renamed,
    }
}
