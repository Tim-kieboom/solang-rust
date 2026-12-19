pub mod internal_type;
pub mod keyword;
pub mod symbol;
use std::fmt::Display;

use utils::{
    collections::shared_str::{SharedStr, SharedStrFactory},
    span::Span,
};

use crate::token::{internal_type::InternalType, keyword::Keyword, symbol::Symbol};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
    /// `'a`, `'_`, `'static`: the name without the quote.
    Lifetime(Ident),
    /// `/// text` or `//! text`, kept as a token.
    DocComment(DocComment),
}

/// A doc comment with its place in the source, as handed to the parser by `Cursor::take_docs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    /// `//!` documents the enclosing item, `///` the next one.
    pub kind: DocKind,
    pub span: Span,
    /// The text after the marker, without the line break.
    pub text: SharedStr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DocKind {
    /// `//!`: code doc is owned by, documents of the enclosing item
    Inner,
    /// `///`: code doc is owned by, the next ast node
    Node,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DocComment {
    /// `//!` documents the enclosing item, `///` the next one.
    pub kind: DocKind,
    /// The text after the marker, without the line break.
    pub text: SharedStr,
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
    /// `b".."` and `br".."`.
    Bytes(Box<[u8]>),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SuffixedNumber {
    pub value: NumberValue,
    pub suffix: InternalType,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum NumberValue {
    Uint(u128),
    /// A negated literal: `-5i8`.
    Int(i128),
    Float(f64),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LiteralString {
    pub kind: StringKind,
    /// The text with escapes resolved. For [`StringKind::Format`] and [`StringKind::FormatArgs`] it is the raw
    /// body (escapes and `{..}` placeholders unparsed): the parser reads the pieces later.
    pub str: SharedStr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StringKind {
    Plain,
    /// `f".."`: builds a `String`.
    Format,
    /// `fstr".."`: builds formatting arguments without allocating.
    FormatArgs,
}
impl LiteralString {
    pub fn new(str: SharedStr) -> Self {
        Self {
            kind: StringKind::Plain,
            str,
        }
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

    pub fn starts_with_capital(&self) -> bool {
        self.as_str().chars().next().is_some_and(char::is_uppercase)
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
            TokenKind::Lifetime(name) => format_args!("'{}", name).fmt(f),
            TokenKind::DocComment(doc) => {
                let marker = if doc.kind.is_node() { "///" } else { "//!" };
                format_args!("{marker}{}", &*doc.text).fmt(f)
            }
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
                NumberValue::Int(num) => format_args!("{num}{suffix}").fmt(f),
                NumberValue::Float(num) => format_args!("{num}{suffix}").fmt(f),
            },
            Literal::Char(ch) => format_args!("{ch:?}").fmt(f),
            Literal::Bytes(bytes) => format_args!("b{:?}", String::from_utf8_lossy(bytes)).fmt(f),
            Literal::Bool(con) => format_args!("{con}").fmt(f),
            Literal::String(literal_string) => {
                let tag = match literal_string.kind {
                    StringKind::Plain => "",
                    StringKind::Format => "f",
                    StringKind::FormatArgs => "fstr",
                };
                format_args!("{tag}{:?}", &*literal_string.str).fmt(f)
            }
        }
    }
}
impl Doc {
    pub fn is_inner(&self) -> bool {
        self.kind == DocKind::Inner
    }
    pub fn is_node(&self) -> bool {
        self.kind == DocKind::Node
    }
}
impl DocKind {
    pub fn is_inner(self) -> bool {
        self == DocKind::Inner
    }
    pub fn is_node(self) -> bool {
        self == DocKind::Node
    }
}
