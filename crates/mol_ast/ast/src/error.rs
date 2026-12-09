use std::{fmt::Display, path::PathBuf};

use thiserror::Error;
use tokenizer::{error::TokenFault, token::TokenKind};
use utils::{
    collections::id_arena::{ArenaId, IdArenaError},
    fault::FaultMode,
    span::Span,
};

pub enum TryError<E, N> {
    Error(E),
    NotValue(N),
}

pub type Result<T = ()> = std::result::Result<T, Fault>;
pub type TryResult<T = (), N = Fault, E = Fault> = std::result::Result<T, TryError<E, N>>;

#[allow(non_snake_case)]
pub const fn TryOk<T, E>(value: T) -> TryResult<T, E> {
    Ok(value)
}

#[allow(non_snake_case)]
pub const fn TryNotValue<T, N>(err: N) -> TryResult<T, N> {
    Err(TryError::NotValue(err))
}

#[allow(non_snake_case)]
pub const fn TryErr<T, E, N>(fault: E) -> TryResult<T, N, E> {
    Err(TryError::Error(fault))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Fault {
    pub span: Span,
    pub kind: FaultKind,
    pub mode: FaultMode,
}

#[derive(Debug, Clone, Error, serde::Serialize, serde::Deserialize)]
pub enum FaultKind {
    #[error("{0}")]
    Custom(Box<str>),

    #[error("{0}")]
    Token(#[from] tokenizer::error::TokenFaultKind),

    #[error("{0}")]
    Io(#[from] PathError),

    #[error("expected ident got `{0}`")]
    ExpectedIdent(TokenKind),

    #[error("ident invalid here")]
    InvalidForIdent,

    #[error("expected: `{}` but found: `{}`", expected, found)]
    ExpectedExactToken { expected: Box<str>, found: Box<str> },

    #[error("'{0}' should be a assign symbool")]
    ExpectedAssignSymbol(TokenKind),

    #[error("{0}")]
    IdArena(Box<str>),

    #[error("`{0}` invalid in import")]
    InvalidInImport(TokenKind),
    #[error("invalid import path")]
    InvalidImportPath,
}

#[derive(Debug, Clone, Error, serde::Serialize, serde::Deserialize)]
pub struct PathError {
    pub path: PathBuf,
    pub io_error: Box<str>,
}

impl<Id: ArenaId> From<IdArenaError<Id>> for FaultKind {
    fn from(value: IdArenaError<Id>) -> Self {
        Self::IdArena(value.to_string().into_boxed_str())
    }
}

impl From<TokenFault> for Fault {
    fn from(value: TokenFault) -> Self {
        Self {
            mode: value.mode,
            span: value.span,
            kind: value.kind.into(),
        }
    }
}

impl Fault {
    pub fn empty() -> Self {
        Self {
            span: Span::new_error(),
            mode: FaultMode::Error,
            kind: FaultKind::Custom("".to_string().into_boxed_str()),
        }
    }

    pub fn new_error(kind: FaultKind, span: Span) -> Self {
        Self {
            span,
            mode: FaultMode::Error,
            kind,
        }
    }
}

/// Utility trait for converting `Result` to `TryResult`.
pub trait ResultTryErr<T, R> {
    fn try_err(self) -> TryResult<T, R>;
}

impl<T, E1, E2> ResultTryErr<T, E2> for std::result::Result<T, E1>
where
    Fault: From<E1>,
{
    fn try_err(self) -> TryResult<T, E2> {
        match self {
            Ok(val) => TryOk(val),
            Err(err) => TryErr(err.into()),
        }
    }
}

impl PathError {
    pub fn new(io: std::io::Error, path: impl Into<PathBuf>) -> Self {
        Self {
            io_error: io.to_string().into_boxed_str(),
            path: path.into(),
        }
    }
}

impl Display for PathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        format_args!("error: {} at path: {:?}", self.io_error, self.path).fmt(f)
    }
}
