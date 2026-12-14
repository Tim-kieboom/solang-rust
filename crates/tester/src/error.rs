use std::fmt::Display;

use thiserror::Error;
#[cfg(debug_assertions)]
use utils::fault::Backtrace;
use utils::{
    fault::{FaultMode, Faultable},
    span::Span,
};

pub type MolResult<T = ()> = Result<T, MolFault>;

pub struct MolFault {
    span: Span,
    mode: FaultMode,
    kind: MolErrorKind,
    #[cfg(debug_assertions)]
    backtrace: Backtrace,
}
impl Faultable<MolErrorKind> for MolFault {
    fn kind(&self) -> &MolErrorKind {
        &self.kind
    }

    fn span(&self) -> &Span {
        &self.span
    }

    fn mode(&self) -> &FaultMode {
        &self.mode
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &utils::fault::Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: MolErrorKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            mode,
            kind,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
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

impl From<ast::Fault> for MolFault {
    fn from(value: ast::Fault) -> Self {
        Self {
            kind: value.kind.into(),
            mode: value.mode,
            span: value.span,
            #[cfg(debug_assertions)]
            backtrace: value.backtrace,
        }
    }
}
impl From<tokenizer::error::TokenFault> for MolFault {
    fn from(value: tokenizer::error::TokenFault) -> Self {
        Self {
            kind: value.kind.into(),
            mode: value.mode,
            span: value.span,
            #[cfg(debug_assertions)]
            backtrace: value.backtrace,
        }
    }
}
