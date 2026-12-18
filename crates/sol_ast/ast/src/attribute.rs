//! Attributes and doc comments (GRAMMAR 5.11). The parser does not interpret them: the arguments are the
//! tokens between the parentheses.

use tokenizer::token::{Literal, LiteralString, Token, TokenKind};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::Span,
};

/// `#[name]`, `#[name(args)]` or, with `inner`, `#![name(args)]`.
///
/// A doc comment is the attribute `doc` with one string argument ([`Attribute::doc`]).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Attribute {
    /// `#![..]` and `//!` apply to the enclosing file, `#[..]` and `///` to what follows.
    pub inner: bool,
    /// An identifier, or `?` for `#[?]` (5.15).
    pub name: SharedStr,
    /// The tokens between the parentheses (balanced brackets inside), `None` without parentheses.
    pub arguments: Option<Arr<Token>>,
    pub span: Span,
}

impl Attribute {
    pub const DOC: &'static str = "doc";

    pub fn new(name: SharedStr, span: Span) -> Self {
        Self {
            inner: false,
            name,
            arguments: None,
            span,
        }
    }

    /// `/// text` is `#[doc("text")]`, `//! text` is `#![doc("text")]`.
    pub fn doc(text: SharedStr, inner: bool, span: Span) -> Self {
        let literal = Literal::String(LiteralString::new(text));
        let argument = Token::new(TokenKind::Literal(literal), span);
        Self {
            inner,
            name: SharedStr::new(Self::DOC),
            arguments: Some(Arr::from_vec(vec![argument])),
            span,
        }
    }

    pub fn is_doc(&self) -> bool {
        &*self.name == Self::DOC
    }

    /// The text of a doc attribute, `None` for any other attribute or a malformed doc.
    pub fn doc_text(&self) -> Option<&str> {
        if !self.is_doc() {
            return None;
        }

        match self.arguments.as_deref()? {
            [Token {
                kind: TokenKind::Literal(Literal::String(text)),
                ..
            }] => Some(&text.str),
            _ => None,
        }
    }
}
