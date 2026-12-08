use std::fmt::Debug;

use thiserror::Error;

use crate::{
    collections::vec_map::{VecMap, VecMapIndex},
    ids::{IdAlloc, IdGenerator},
};

pub trait ArenaId: IdAlloc + VecMapIndex + Copy + Debug {}
impl<T: IdAlloc + VecMapIndex + Copy + Debug> ArenaId for T {}

#[derive(Debug, Clone, Error)]
pub enum IdArenaError<Id: ArenaId> {
    #[error("id: `{0:?}` not found")]
    NotFound(Id),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct IdArena<Id: ArenaId, T> {
    ids: IdGenerator<Id>,
    nodes: VecMap<Id, T>,
}
impl<Id: ArenaId, T> IdArena<Id, T> {
    pub fn new() -> Self {
        Self {
            ids: IdGenerator::new(),
            nodes: VecMap::default(),
        }
    }

    pub fn alloc(&mut self, node: T) -> Id {
        let id = self.ids.alloc();
        self.nodes.insert(id, node);
        id
    }

    pub fn alloc_new(&mut self, ctor: impl FnOnce(Id) -> T) -> Id {
        let id = self.ids.alloc();
        let node = ctor(id);
        self.nodes.insert(id, node);
        id
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id, &T)> {
        self.nodes.entries()
    }

    pub fn get_mut(&mut self, id: Id) -> Result<&mut T, IdArenaError<Id>> {
        self.nodes.get_mut(id).ok_or(IdArenaError::NotFound(id))
    }

    pub fn get(&self, id: Id) -> Result<&T, IdArenaError<Id>> {
        self.nodes.get(id).ok_or(IdArenaError::NotFound(id))
    }

    pub fn force_get_mut(&mut self, id: Id) -> &mut T {
        self.get_mut(id).expect("should have id")
    }

    pub fn force_get(&self, id: Id) -> &T {
        self.get(id).expect("should have id")
    }
}
impl<Id: ArenaId, T> Default for IdArena<Id, T> {
    fn default() -> Self {
        Self::new()
    }
}
