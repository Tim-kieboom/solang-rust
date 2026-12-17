pub mod internal_type;
pub mod keyword;
pub mod symbol;
use std::fmt::Display;

use utils::{
    collections::shared_str::{SharedStr, SharedStrFactory},
    span::Span,
};

use crate::token::{internal_type::InternalType, keyword::Keyword, symbol::Symbol};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// `true` when at least one newline sits between the previous token and this one.
    ///
    /// Newlines are not tokens: the lexer folds them into this flag (see `docs/GRAMMAR.md`, 1.0).
    #[serde(default)]
    pub nl_before: bool,
}
impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self {
            kind,
            span,
            nl_before: false,
        }
    }

    /// `true` when `self` starts exactly where `prev` ends (no whitespace, comment or newline between).
    pub fn touches(&self, prev: &Token) -> bool {
        prev.span.end == self.span.start
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum TokenKind {
    Invalid(char),
    EndFile,
    /// Legacy. The lexer never produces this; only the legacy `TokenStream` adapter synthesizes it from
    /// [`Token::nl_before`] for the old parser. Delete together with the old parser.
    EndLine,
    Ident(Ident),
    Symbol(Symbol),
    Keyword(Keyword),
    InternalType(InternalType),
    Literal(Literal),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Literal {
    Int(i64),
    Uint(u128),
    Float(f64),
    /// A number with a type suffix: `1u8`, `2.5f32`.
    Suffixed(SuffixedNumber),
    Char(char),
    Bool(bool),
    String(LiteralString),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SuffixedNumber {
    pub value: NumberValue,
    pub suffix: InternalType,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum NumberValue {
    Uint(u128),
    Float(f64),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LiteralString {
    pub fstr: bool,
    pub str: SharedStr,
}
impl LiteralString {
    pub fn new(str: SharedStr) -> Self {
        Self { fstr: false, str }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ident {
    pub span: Span,
    pub str: SharedStr,
}
impl Ident {
    pub fn new(factory: &mut SharedStrFactory, string: &str, span: Span) -> Self {
        Self {
            span,
            str: factory.get_shared_str(string),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.str
    }
}
impl Display for Ident {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.str.fmt(f)
    }
}

impl Display for TokenKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenKind::EndLine => format_args!("\\n").fmt(f),
            TokenKind::EndFile => format_args!("<end of file>").fmt(f),
            TokenKind::Invalid(ch) => format_args!("Invalid({ch})").fmt(f),
            TokenKind::Ident(ident) => format_args!("{}", ident).fmt(f),
            TokenKind::Symbol(symbol) => format_args!("{}", symbol).fmt(f),
            TokenKind::Keyword(keyword) => format_args!("{}", keyword).fmt(f),
            TokenKind::InternalType(ty) => format_args!("{}", ty).fmt(f),
            TokenKind::Literal(literal) => format_args!("{}", literal).fmt(f),
        }
    }
}

impl Display for Literal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Literal::Int(num) => format_args!("{num}").fmt(f),
            Literal::Uint(num) => format_args!("{num}").fmt(f),
            Literal::Float(num) => format_args!("{num}").fmt(f),
            Literal::Suffixed(SuffixedNumber { value, suffix }) => match value {
                NumberValue::Uint(num) => format_args!("{num}{suffix}").fmt(f),
                NumberValue::Float(num) => format_args!("{num}{suffix}").fmt(f),
            },
            Literal::Char(ch) => format_args!("{ch:?}").fmt(f),
            Literal::Bool(con) => format_args!("{con}").fmt(f),
            Literal::String(literal_string) => {
                let tag = if literal_string.fstr { "f" } else { "" };
                format_args!("{tag}{:?}", literal_string.str).fmt(f)
            }
        }
    }
}
