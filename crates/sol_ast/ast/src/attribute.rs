//! Attributes and doc comments (GRAMMAR 5.11). The parser does not interpret them: the arguments are the
//! tokens between the parentheses, kept as [`AttributeToken`]s.

use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::Span,
};
use vocab::{DocKind, Literal, LiteralString};

/// `#[name]`, `#[name(args)]` or, with `inner`, `#![name(args)]`.
///
/// A doc comment is the attribute `doc` with one string argument ([`Attribute::doc`]).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Attribute {
    /// `#![..]` and `//!` apply to the enclosing file, `#[..]` and `///` to what follows.
    pub kind: DocKind,
    /// An identifier, or `?` for `#[?]` (5.15).
    pub name: SharedStr,
    /// The tokens between the parentheses (balanced brackets inside), `None` without parentheses.
    pub arguments: Option<Arr<AttributeToken>>,
    pub span: Span,
}

/// One token of the arguments of an attribute: its spelling and the little the printer and `doc_text` need
/// to know about it. The tree does not hold lexer tokens.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AttributeToken {
    pub kind: AttributeTokenKind,
    /// The token as it is written, `Debug`, `,`, `"text"`.
    pub text: SharedStr,
    pub span: Span,
}

impl AttributeToken {
    pub fn new(kind: AttributeTokenKind, text: SharedStr, span: Span) -> Self {
        Self { kind, text, span }
    }
}

/// The shapes that decide how arguments are spaced when they are printed.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AttributeTokenKind {
    Ident,
    Literal(Literal),
    /// `(` or `[`.
    Open,
    /// `)` or `]`.
    Close,
    Comma,
    Dot,
    /// Any other token: a keyword, an operator, a type name.
    Other,
}
impl Attribute {
    pub const DOC: &'static str = "doc";

    pub fn new(name: SharedStr, span: Span) -> Self {
        Self {
            name,
            span,
            arguments: None,
            kind: DocKind::Node,
        }
    }

    /// `/// text` is `#[doc("text")]`, `//! text` is `#![doc("text")]`.
    pub fn doc(text: SharedStr, kind: DocKind, span: Span) -> Self {
        let literal = Literal::String(LiteralString::new(text));
        let text = SharedStr::new(&literal.to_string());
        let argument = AttributeToken::new(AttributeTokenKind::Literal(literal), text, span);
        Self {
            kind,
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
            [
                AttributeToken {
                    kind: AttributeTokenKind::Literal(Literal::String(text)),
                    ..
                },
            ] => Some(&text.str),
            _ => None,
        }
    }
}
