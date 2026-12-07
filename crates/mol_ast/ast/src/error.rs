use thiserror::Error;
use tokenizer::error::TokenFault;
use utils::{fault::FaultKind, span::Span};

pub type AstResult<T = ()> = Result<T, AstFault>;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AstFault {
    pub span: Span,
    pub mode: FaultKind,
    pub kind: AstFaultKind,
}

#[derive(Debug, Clone, Error, serde::Serialize, serde::Deserialize)]
pub enum AstFaultKind {
    #[error("{0}")]
    Token(#[from] tokenizer::error::TokenFaultKind),

    #[error("fail to canonize file path: {0}")]
    FailedToCanonize(Box<str>),
}

impl From<TokenFault> for AstFault {
    fn from(value: TokenFault) -> Self {
        Self {
            mode: value.mode,
            span: value.span,
            kind: value.kind.into(),
        }
    }
}

impl AstFault {
    pub fn new_error(kind: AstFaultKind, span: Span) -> Self {
        Self {
            span,
            mode: FaultKind::Error,
            kind,
        }
    }
}
