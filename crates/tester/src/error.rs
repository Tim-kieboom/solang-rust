use std::{fmt::Display, path::Path, sync::Arc};

use thiserror::Error;
use utils::{
    collections::id_arena::IdArena,
    span::{FileId, Span},
};

pub type MolResult<T = ()> = Result<T, MolError>;

pub struct DisplayError<'a> {
    files: &'a IdArena<FileId, Arc<Path>>,
    error: &'a MolError,
}

#[derive(Debug, Clone)]
pub struct MolError {
    pub kind: MolErrorKind,
    pub span: Span,
}

#[derive(Debug, Clone, Error)]
pub enum MolErrorKind {
    #[error("{0}")]
    Reader(#[from] ast::PathError),

    #[error("{0}")]
    Token(#[from] tokenizer::error::TokenFaultKind),
    #[error("{0}")]
    Ast(#[from] ast::FaultKind),
}

impl MolError {
    pub fn new_empty_span(kind: MolErrorKind) -> Self {
        Self {
            kind,
            span: Span::new_error(),
        }
    }

    pub fn to_display<'a>(&'a self, files: &'a IdArena<FileId, Arc<Path>>) -> DisplayError<'a> {
        DisplayError { files, error: self }
    }
}

impl<'a> Display for DisplayError<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.files.get(self.error.span.path) {
            Ok(path) => format_args!(
                "{}:{}; {}",
                path.as_os_str().to_string_lossy(),
                self.error.span,
                self.error.kind
            )
            .fmt(f),
            Err(_) => format_args!("{}; {}", self.error.span, self.error.kind).fmt(f),
        }
    }
}

impl From<ast::Fault> for MolError {
    fn from(value: ast::Fault) -> Self {
        Self {
            kind: value.kind.into(),
            span: value.span,
        }
    }
}
impl From<tokenizer::error::TokenFault> for MolError {
    fn from(value: tokenizer::error::TokenFault) -> Self {
        Self {
            kind: value.kind.into(),
            span: value.span,
        }
    }
}
