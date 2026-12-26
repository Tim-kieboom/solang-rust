use faults::{Details, FaultMode, Faultable};
use std::num::{ParseFloatError, ParseIntError};

use thiserror::Error;
use utils::define_tagged_enum;
use utils::span::Span;

pub type TokenResult<T = ()> = Result<T, TokenFault>;

#[derive(Debug, Clone)]
pub struct TokenFault {
    pub(crate) span: Span,
    pub(crate) mode: FaultMode,
    pub(crate) kind: TokenFaultKind,
    pub(crate) details: Details,
    #[cfg(debug_assertions)]
    pub(crate) backtrace: faults::Backtrace,
}

impl TokenFault {
    /// The span, the mode and the kind, for a stage that wraps the fault in a fault of its own.
    pub fn into_parts(self) -> (Span, FaultMode, TokenFaultKind, Details) {
        (self.span, self.mode, self.kind, self.details)
    }
}

define_tagged_enum! {
    #[derive(Debug, Clone, Error)]
    pub enum TokenFaultKind => TokenFaultTag {
        #[error("{0}")]
        Utf8(Box<str>),
        #[error("{0}")]
        ParseNumber(#[from] ParseError),
        #[error("`{0}` is invalid token")]
        InvalidToken(Box<str>),
        #[error("the source is not valid UTF-8")]
        InvalidUtf8,
        #[error("a lone carriage return: lines end with `\\n` or `\\r\\n`")]
        BareCarriageReturn,
        #[error("NUL character in the source")]
        NulInSource,
        #[error(
            "bidirectional control character U+{0:04X} can make code read differently from how it parses"
        )]
        BidiControl(u32),
        #[error("identifiers are ASCII only, found `{0}`")]
        NonAsciiIdentifier(char),
    }
}

define_tagged_enum! {
    #[derive(Debug, Clone, Error)]
    pub enum ParseError => ParseTag {
        #[error("float can not have muliple decimal points")]
        MoreThanOneDot,
        #[error("expected digit after decimal point")]
        NoDigitAfterDot,
        #[error("expected digits after `0x`, `0b` or `0o`")]
        NoDigitsAfterPrefix,
        #[error("`{0}` is not a valid number suffix here")]
        BadSuffix(Box<str>),
        #[error("unterminated string literal")]
        UnterminatedString,
        #[error("unterminated block comment: `/*` needs a matching `*/`")]
        UnterminatedComment,
        #[error("unterminated char literal")]
        UnterminatedChar,
        #[error("unknown escape sequence: \\{0}")]
        UnknownEscapeInString(char),
        #[error("`\\u{{..}}` needs 1 to 6 hex digits in braces that form a Unicode scalar value")]
        BadUnicodeEscape,
        #[error("`\\x{0:X}` is above `\\x7F`: only byte strings allow it")]
        HexEscapeOutOfRange(u32),
        #[error("`{0}` is not ASCII: a byte string holds ASCII or `\\xHH` escapes")]
        NonAsciiInByteString(char),
        #[error("unexpected end escape sequence")]
        UnexpectedEndEscapeInString,

        #[error("{0}")]
        Float(Box<str>),
        #[error("{0}")]
        Int(Box<str>),
    }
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
        Self::Int(value.to_string().into_boxed_str())
    }
}

impl Faultable<TokenFaultKind> for TokenFault {
    fn kind(&self) -> &TokenFaultKind {
        &self.kind
    }

    fn span(&self) -> &Span {
        &self.span
    }

    fn mode(&self) -> &FaultMode {
        &self.mode
    }

    fn name(&self) -> &'static str {
        self.kind.name()
    }

    fn details(&self) -> &Details {
        &self.details
    }

    fn details_mut(&mut self) -> &mut Details {
        &mut self.details
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &faults::Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: TokenFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            span,
            mode,
            kind,
            details: Details::default(),
            #[cfg(debug_assertions)]
            backtrace: faults::Backtrace::capture_or_empty(),
        }
    }
}
