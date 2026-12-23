pub mod internal_type;
pub mod keyword;
pub mod symbol;
use std::fmt::Display;

use utils::{collections::shared_str::SharedStr, span::Span};

use crate::token::{keyword::Keyword, symbol::Symbol};
pub use vocab::{
    DocKind, Ident, InternalType, Literal, LiteralString, NumberValue, StringKind, SuffixedNumber,
};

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

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DocComment {
    /// `//!` documents the enclosing item, `///` the next one.
    pub kind: DocKind,
    /// The text after the marker, without the line break.
    pub text: SharedStr,
}

impl Display for TokenKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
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

impl Doc {
    pub fn is_inner(&self) -> bool {
        self.kind == DocKind::Inner
    }
    pub fn is_node(&self) -> bool {
        self.kind == DocKind::Node
    }
}
