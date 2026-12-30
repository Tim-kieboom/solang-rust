//! Finds the source files of a crate in a [`FileSystem`].
//!
//! The walk is deterministic: the entries of a folder are sorted by name, files come before subfolders, and in
//! the root package `main` and `lib` (`.sol` or `.gol`) come first. Symlinks are never followed, folders that start
//! with a `.` are skipped, and a folder without `.sol` or `.gol` files is not a package.

use ast::Language;
use collect::Layer;

use crate::fault::PathError;
use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
};

use crate::file_system::{EntryKind, FileSystem};

const SOURCE_FOLDER: &str = "src";
const TESTS_FOLDER: &str = "tests";
/// `main` and `lib` are the roots, in this order, in either language.
const ROOT_NAMES: [&str; 2] = ["main", "lib"];
const TEST_PREFIX: &str = "test_";
const BENCH_PREFIX: &str = "bench_";

/// Which files a build reads (GRAMMAR 2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `test_*` files, `bench_*` files and the `tests/` folder are not read, not even parsed.
    Normal,
    /// Everything is read, including `tests/` next to `src/`.
    Test,
}

/// One `.sol` or `.gol` file and the package it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: PathBuf,
    /// The folder of the file, relative to the crate folder: `src` for the root package, `src/net` and
    /// `tests` for the others.
    pub package: PathBuf,
    pub language: Language,
}

/// What the walk found.
#[derive(Debug, Default)]
pub(crate) struct Discovery {
    pub(crate) files: Vec<SourceFile>,
    /// Folders that could not be read; the walk went on without them.
    pub(crate) unreadable: Vec<PathError>,
    /// The root package has a `main` or a `lib` file.
    pub(crate) has_root_file: bool,
    /// Packages that hold both `.sol` and `.gol` files (`MixedPackage`, GOL.md 1), once each.
    pub(crate) mixed: Vec<PathBuf>,
}

/// The files of the crate in `crate_folder`, in parse order: `src/` first, then `tests/` (only in test mode).
pub(crate) fn discover(
    file_system: &impl FileSystem,
    crate_folder: &Path,
    mode: Mode,
) -> Discovery {
    let mut discovery = Discovery::default();

    let source = crate_folder.join(SOURCE_FOLDER);
    walk(
        file_system,
        &source,
        Path::new(SOURCE_FOLDER),
        mode,
        Root::Source,
        &mut discovery,
    );
    discovery.has_root_file = discovery
        .files
        .iter()
        .any(|file| file.package == Path::new(SOURCE_FOLDER) && is_root_file(&file.path));

    if mode == Mode::Test {
        let tests = crate_folder.join(TESTS_FOLDER);
        if file_system.is_folder(&tests) {
            walk(
                file_system,
                &tests,
                Path::new(TESTS_FOLDER),
                mode,
                Root::Tests,
                &mut discovery,
            );
        }
    }

    discovery
}

/// Which of the two roots a walk started from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Root {
    Source,
    Tests,
}

fn walk(
    file_system: &impl FileSystem,
    folder: &Path,
    package: &Path,
    mode: Mode,
    root: Root,
    discovery: &mut Discovery,
) {
    let (mut files, mut folders) = match read_sorted(file_system, folder) {
        Ok(entries) => entries,
        Err(error) => {
            discovery.unreadable.push(PathError::new(error, folder));
            return;
        }
    };

    files.retain(|path| language_of(path).is_some() && !is_skipped(path, mode));
    let at_root = root == Root::Source && package == Path::new(SOURCE_FOLDER);
    if at_root {
        // `main.sol` and `lib.sol` first, in that order
        files.sort_by_key(|path| root_rank(path));
    }

    let mut languages = vec![];
    for path in files {
        let Some(language) = language_of(&path) else {
            continue;
        };
        if !languages.contains(&language) {
            languages.push(language);
        }
        discovery.files.push(SourceFile {
            path,
            package: package.to_path_buf(),
            language,
        });
    }
    if languages.len() > 1 {
        discovery.mixed.push(package.to_path_buf());
    }

    folders.retain(|path| !is_hidden(path));
    for child in folders {
        let Some(name) = child.file_name() else {
            continue;
        };
        walk(
            file_system,
            &child,
            &package.join(name),
            mode,
            root,
            discovery,
        );
    }
}

/// The files and the folders of `folder`, each sorted by name. Symlinks are in neither list.
fn read_sorted(
    file_system: &impl FileSystem,
    folder: &Path,
) -> io::Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let mut files = vec![];
    let mut folders = vec![];

    for entry in file_system.list(folder)? {
        match entry.kind {
            EntryKind::File => files.push(entry.path),
            EntryKind::Folder => folders.push(entry.path),
            EntryKind::Link => {}
        }
    }

    files.sort_by(|left, right| left.file_name().cmp(&right.file_name()));
    folders.sort_by(|left, right| left.file_name().cmp(&right.file_name()));
    Ok((files, folders))
}

fn language_of(path: &Path) -> Option<Language> {
    Language::from_extension(path.extension().and_then(OsStr::to_str)?)
}

fn is_hidden(path: &Path) -> bool {
    file_name(path).starts_with('.')
}

/// The layer a file is in: a `test_*` or `bench_*` file, and everything under `tests/`, is above its package.
pub(crate) fn layer_of(path: &Path, package: &Path) -> Layer {
    if package.starts_with(TESTS_FOLDER) || is_test_name(path) {
        Layer::Test
    } else {
        Layer::Package
    }
}

fn is_test_name(path: &Path) -> bool {
    let name = file_name(path);
    name.starts_with(TEST_PREFIX) || name.starts_with(BENCH_PREFIX)
}

/// `test_*` and `bench_*` files are only read in test mode.
fn is_skipped(path: &Path, mode: Mode) -> bool {
    mode == Mode::Normal && is_test_name(path)
}

fn is_root_file(path: &Path) -> bool {
    root_rank(path) < ROOT_NAMES.len()
}

/// `main` is 0, `lib` is 1 and every other file is 2, so a stable sort keeps the name order.
fn root_rank(path: &Path) -> usize {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    ROOT_NAMES
        .iter()
        .position(|root| *root == stem)
        .unwrap_or(ROOT_NAMES.len())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}
