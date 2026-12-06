pub mod fs_provider;
use std::sync::Arc;
use utils::collections::{array::Arr, shared_str::SharedStr};

/// `crate.net.http` -> ["net", "http"]; the root package is empty.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct PackagePath(Arr<SharedStr>);
impl PackagePath {
    pub fn new(arr: Arr<SharedStr>) -> Self {
        Self(arr)
    }

    pub fn as_slice(&self) -> &[SharedStr] {
        &self.0
    }
}

/// One source file as read from the provider. No FileId yet.
pub struct RawFile {
    pub name: Box<str>, // "a.mol", for diagnostics
    pub bytes: Arc<[u8]>,
}

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("package `{0:?}` not found")]
    PackageNotFound(PackagePath),
    #[error("could not read `{path}`: {source}")]
    Io {
        path: Box<str>,
        source: std::io::Error,
    },
}

pub trait SourceProvider {
    /// All `.mol` files directly in the package folder, in a stable order.
    fn read_package(&self, package: &PackagePath) -> Result<Arr<RawFile>, SourceError>;
}
