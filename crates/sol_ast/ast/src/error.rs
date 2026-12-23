use thiserror::Error;
use utils::collections::id_arena::{ArenaId, IdArenaError};

pub type Result<T = ()> = std::result::Result<T, Error>;

/// A failure of the context itself: an id that names no crate. The faults of the source text belong to
/// the stages that read it (the parser's are `parser::Fault`).
#[derive(Debug, Clone, Error, serde::Serialize, serde::Deserialize)]
pub enum Error {
    #[error("{0}")]
    IdArena(Box<str>),
}

impl<Id: ArenaId> From<IdArenaError<Id>> for Error {
    fn from(value: IdArenaError<Id>) -> Self {
        Self::IdArena(value.to_string().into_boxed_str())
    }
}
