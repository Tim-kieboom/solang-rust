use std::num::{ParseFloatError, ParseIntError};

use thiserror::Error;
use utils::span::Span;

pub type TokenResult<T = ()> = Result<T, TokenError>;

pub struct TokenError {
    pub span: Span,
    pub kind: TokenErrorKind,
}

#[derive(Debug, Clone, Error)]
pub enum TokenErrorKind {
    #[error("{0}")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("{0}")]
    ParseNumber(#[from] ParseError),
    #[error("`{0}` is invalid token")]
    InvalidToken(Box<str>),
}

#[derive(Debug, Clone, Error)]
pub enum ParseError {
    #[error("float can not have muliple decimal points")]
    MoreThenOneDot,
    #[error("expected digit after decimal point")]
    NoDigitAfterDot,
    #[error("unterminated string literal")]
    UnterminatedString,
    #[error("unterminated char literal")]
    UnterminatedChar,
    #[error("unknown escape sequence: \\{0}")]
    UnknownEscapeInString(char),
    #[error("invalid escape sequence: {0}")]
    InvalidEscapeInString(u32),
    #[error("unexpected end escape sequence")]
    UnexpectedEndEscapeInString,

    #[error("{0}")]
    Float(#[from] ParseFloatError),
    #[error("{0}")]
    Int(#[from] ParseIntError),
}
