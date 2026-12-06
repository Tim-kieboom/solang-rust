use std::{fmt::Display, sync::Arc};

use thiserror::Error;
use tokenizer::declare_store::DeclareStore;
use utils::span::Span;

pub type MolResult<T = ()> = Result<T, MolError>;

pub struct DisplayError<'a> {
    declare_store: &'a DeclareStore,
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
    Io(Arc<std::io::Error>),

    #[error("{0}")]
    Token(#[from] tokenizer::error::TokenErrorKind),
}

impl MolError {
    pub fn to_display<'a>(&'a self, declare_store: &'a DeclareStore) -> DisplayError<'a> {
        DisplayError {
            declare_store,
            error: self,
        }
    }
}

impl<'a> Display for DisplayError<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.declare_store.get_file(self.error.span.path) {
            Some(path) => format_args!("{path:?}:{}; {}", self.error.span, self.error.kind).fmt(f),
            None => format_args!("{}; {}", self.error.span, self.error.kind).fmt(f),
        }
    }
}

impl From<tokenizer::error::TokenError> for MolError {
    fn from(value: tokenizer::error::TokenError) -> Self {
        Self {
            kind: value.kind.into(),
            span: value.span,
        }
    }
}

impl From<std::io::Error> for MolErrorKind {
    fn from(value: std::io::Error) -> Self {
        Self::Io(Arc::new(value))
    }
}
