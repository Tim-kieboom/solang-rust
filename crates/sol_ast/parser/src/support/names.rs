//! The identifiers that the grammar gives a meaning without making them keywords.

use ast::Fault;
use tokenizer::{
    Cursor,
    token::{Ident, TokenKind, symbol::Symbol},
};

use crate::FaultCursor;

const DISCARD: &str = "_";
const SUPER: &str = "super";
const THIS_TYPE: &str = "This";

/// `_`: the name that discards a value, matches anything, or leaves a length to be inferred.
pub(crate) fn is_discard(ident: &Ident) -> bool {
    ident.as_str() == DISCARD
}

/// `super`, as in `pub(super)`.
pub(crate) fn is_super(ident: &Ident) -> bool {
    ident.as_str() == SUPER
}

/// `This`, the receiver type inside a method block and the name of a cast definition.
pub(crate) fn is_this_type(kind: &TokenKind) -> bool {
    matches!(kind, TokenKind::Ident(ident) if ident.as_str() == THIS_TYPE)
}

/// Whether the token `offset` places ahead starts `This .`, the head of a cast definition.
pub(crate) fn cast_starts_at(cursor: &mut FaultCursor, offset: usize) -> bool {
    is_this_type(&cursor.nth(offset).kind)
        && matches!(cursor.nth(offset + 1).kind, TokenKind::Symbol(Symbol::Dot))
}
