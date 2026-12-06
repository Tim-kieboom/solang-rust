use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use utils::{collections::vec_map::VecMap, ids::IdGenerator, span::FileId};

#[derive(Debug, Clone)]
pub struct DeclareStore {
    files: VecMap<FileId, Arc<Path>>,
    file_id: IdGenerator<FileId>,
}
impl DeclareStore {
    pub fn new() -> Self {
        Self {
            files: VecMap::const_default(),
            file_id: IdGenerator::default(),
        }
    }

    pub fn insert_file(&mut self, path: impl Into<PathBuf>) -> FileId {
        let id = self.file_id.alloc();
        let pathbuf = path.into();
        self.files
            .insert(id, pathbuf.canonicalize().unwrap().into());
        id
    }

    pub fn get_file(&self, id: FileId) -> Option<&Arc<Path>> {
        self.files.get(id)
    }
}

impl Default for DeclareStore {
    fn default() -> Self {
        Self::new()
    }
}
