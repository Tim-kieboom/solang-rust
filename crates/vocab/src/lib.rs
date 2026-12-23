//! The words of the source text that the lexer and the later stages share: names, literals and the built-in
//! types. They live here so that name resolution does not depend on the token representation.

pub mod internal_type;

use std::fmt::Display;

use utils::{
    collections::shared_str::{SharedStr, SharedStrFactory},
    span::Span,
};

pub use internal_type::InternalType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DocKind {
    /// `//!`: code doc is owned by, documents of the enclosing item
    Inner,
    /// `///`: code doc is owned by, the next ast node
    Node,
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

impl DocKind {
    pub fn is_inner(self) -> bool {
        self == DocKind::Inner
    }
    pub fn is_node(self) -> bool {
        self == DocKind::Node
    }
}
