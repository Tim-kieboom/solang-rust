use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A crate folder in the temporary directory of the system, removed again when it is dropped.
pub(crate) struct TemporaryCrate {
    folder: PathBuf,
}

impl TemporaryCrate {
    pub(crate) fn new() -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sol_compiler_test_{}_{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).expect("the temporary folder is created");
        Self { folder }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.folder
    }

    /// Writes a file (and the folders in front of it) relative to the crate folder.
    pub(crate) fn file(&self, relative: &str, content: &str) -> &Self {
        self.bytes(relative, content.as_bytes())
    }

    pub(crate) fn bytes(&self, relative: &str, content: &[u8]) -> &Self {
        let path = self.folder.join(relative);
        fs::create_dir_all(path.parent().expect("a file has a folder")).expect("folders");
        fs::write(&path, content).expect("the file is written");
        self
    }

    pub(crate) fn folder(&self, relative: &str) -> &Self {
        fs::create_dir_all(self.folder.join(relative)).expect("the folder is created");
        self
    }

    /// `relative` of every path, with `/` as the separator, for comparing in tests.
    pub(crate) fn relative(
        &self,
        paths: impl IntoIterator<Item = impl AsRef<Path>>,
    ) -> Vec<String> {
        paths
            .into_iter()
            .map(|path| {
                let path = path.as_ref();
                let path = path.strip_prefix(&self.folder).unwrap_or(path);
                path.to_string_lossy().replace('\\', "/")
            })
            .collect()
    }
}

impl Drop for TemporaryCrate {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}
