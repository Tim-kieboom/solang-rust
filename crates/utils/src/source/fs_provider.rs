use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::collections::array::Arr;
use crate::source::{PackagePath, RawFile, SourceError, SourceProvider};

pub struct FsProvider {
    root: PathBuf,
}
impl FsProvider {
    /// `root` is the folder of the root package (the `src/` folder).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn package_dir(&self, package: &PackagePath) -> PathBuf {
        let mut dir = self.root.clone();
        for segment in package.as_slice() {
            dir.push(&**segment);
        }
        dir
    }
}

impl SourceProvider for FsProvider {
    fn read_package(&self, package: &PackagePath) -> Result<Arr<RawFile>, SourceError> {
        let dir = self.package_dir(package);
        if !dir.is_dir() {
            return Err(SourceError::PackageNotFound(package.clone()));
        }

        let io_error = |path: &Path, source: std::io::Error| SourceError::Io {
            path: path.display().to_string().into_boxed_str(),
            source,
        };

        let mut files = Vec::new();
        for entry in fs::read_dir(&dir).map_err(|err| io_error(&dir, err))? {
            let path = entry.map_err(|err| io_error(&dir, err))?.path();

            // only `.mol` files; sub folders are other packages, not part of this one
            let is_mol = path.extension().is_some_and(|ext| ext == "mol");
            if !is_mol || !path.is_file() {
                continue;
            }

            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();

            let bytes = fs::read(&path).map_err(|err| io_error(&path, err))?;
            files.push(RawFile {
                name: name.into_boxed_str(),
                bytes: Arc::from(bytes),
            });
        }

        // `read_dir` order is platform dependent, sort so FileIds and errors are stable
        files.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Arr::from_vec(files))
    }
}

/// For tests: no disk at all.
#[derive(Default)]
pub struct MemoryProvider {
    packages: std::collections::HashMap<PackagePath, Vec<(String, Vec<u8>)>>,
}
impl MemoryProvider {
    pub fn with_file(mut self, package: PackagePath, name: &str, text: &str) -> Self {
        self.packages
            .entry(package)
            .or_default()
            .push((name.into(), text.as_bytes().to_vec()));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unique temp folder, removed on drop.
    struct TempDir(PathBuf);
    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("mol_source_{}_{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, relative: &str, content: &str) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn path(segments: &[&str]) -> PackagePath {
        PackagePath::new(
            segments
                .iter()
                .map(|s| crate::collections::shared_str::SharedStr::new(s))
                .collect(),
        )
    }

    fn names(files: &Arr<RawFile>) -> Vec<&str> {
        files.iter().map(|file| &*file.name).collect()
    }

    #[test]
    fn reads_only_mol_files_sorted_by_name() {
        let dir = TempDir::new("sorted");
        dir.write("b.mol", "b");
        dir.write("a.mol", "a");
        dir.write("notes.txt", "x");
        let provider = FsProvider::new(&dir.0);

        let files = provider.read_package(&PackagePath::default()).ok().unwrap();

        assert_eq!(names(&files), vec!["a.mol", "b.mol"]);
        assert_eq!(&*files[0].bytes, b"a");
    }

    #[test]
    fn nested_package_reads_its_own_folder_only() {
        let dir = TempDir::new("nested");
        dir.write("top.mol", "");
        dir.write("net/a.mol", "");
        dir.write("net/http/b.mol", "");
        let provider = FsProvider::new(&dir.0);

        let files = provider.read_package(&path(&["net"])).ok().unwrap();

        assert_eq!(names(&files), vec!["a.mol"]);
    }

    #[test]
    fn missing_package_is_package_not_found() {
        let dir = TempDir::new("missing");
        let provider = FsProvider::new(&dir.0);

        let result = provider.read_package(&path(&["nope"]));

        assert!(matches!(result, Err(SourceError::PackageNotFound(_))));
    }

    #[test]
    fn folder_without_mol_files_is_an_empty_package() {
        let dir = TempDir::new("empty");
        dir.write("net/readme.txt", "");
        let provider = FsProvider::new(&dir.0);

        let files = provider.read_package(&path(&["net"])).ok().unwrap();

        assert!(files.is_empty());
    }

    #[test]
    fn bytes_are_returned_unchanged_even_when_not_utf8() {
        let dir = TempDir::new("bytes");
        fs::write(dir.0.join("a.mol"), [0xff, 0xfe, 0x00]).unwrap();
        let provider = FsProvider::new(&dir.0);

        let files = provider.read_package(&PackagePath::default()).ok().unwrap();

        assert_eq!(&*files[0].bytes, &[0xff, 0xfe, 0x00]);
    }
}
