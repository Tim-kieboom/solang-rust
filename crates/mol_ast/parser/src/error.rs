use thiserror::Error;
use tokenizer::error::TokenError;
use utils::span::Span;

pub type ParseResult<T = ()> = Result<T, ParseError>;
pub struct ParseError {
    pub span: Span,
    pub kind: ParseErrorKind,
}

#[derive(Debug, Clone, Error)]
pub enum ParseErrorKind {
    #[error("{0}")]
    Token(#[from] tokenizer::error::TokenErrorKind),
}

impl From<TokenError> for ParseError {
    fn from(value: TokenError) -> Self {
        Self {
            span: value.span,
            kind: value.kind.into(),
        }
    }
}
