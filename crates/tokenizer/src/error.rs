use std::num::{ParseFloatError, ParseIntError};

use thiserror::Error;
use utils::{fault::FaultMode, span::Span};

pub type TokenResult<T = ()> = Result<T, TokenFault>;

pub struct TokenFault {
    pub span: Span,
    pub mode: FaultMode,
    pub kind: TokenFaultKind,
}

#[derive(Debug, Clone, Error, serde::Serialize, serde::Deserialize)]
pub enum TokenFaultKind {
    #[error("{0}")]
    Utf8(Box<str>),
    #[error("{0}")]
    ParseNumber(#[from] ParseError),
    #[error("`{0}` is invalid token")]
    InvalidToken(Box<str>),
}

#[derive(Debug, Clone, Error, serde::Serialize, serde::Deserialize)]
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
    Float(Box<str>),
    #[error("{0}")]
    Int(Box<str>),
}

impl From<std::str::Utf8Error> for TokenFaultKind {
    fn from(value: std::str::Utf8Error) -> Self {
        Self::Utf8(value.to_string().into_boxed_str())
    }
}

impl From<ParseFloatError> for ParseError {
    fn from(value: ParseFloatError) -> Self {
        Self::Float(value.to_string().into_boxed_str())
    }
}

impl From<ParseIntError> for ParseError {
    fn from(value: ParseIntError) -> Self {
        Self::Float(value.to_string().into_boxed_str())
    }
}
