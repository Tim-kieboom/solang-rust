pub mod keyword;
pub mod symbol;
use std::fmt::Display;

use utils::{
    collections::shared_str::{SharedStr, SharedStrFactory},
    span::Span,
};

use crate::token::{keyword::Keyword, symbol::Symbol};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}
impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum TokenKind {
    Invalid(char),
    EndFile,
    EndLine,
    Ident(Ident),
    Symbol(Symbol),
    Keyword(Keyword),
    Literal(Literal),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Literal {
    Int(i64),
    Uint(u64),
    Float(f64),
    Char(char),
    Bool(bool),
    String(LiteralString),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LiteralString {
    pub fstr: bool,
    pub str: SharedStr,
}
impl LiteralString {
    pub fn new(str: SharedStr) -> Self {
        Self { fstr: false, str }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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
}
impl Display for Ident {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.str.fmt(f)
    }
}
