//! Patterns for declarations and loops (GRAMMAR 4.1).
//!
//! ```text
//! declare_pattern = [modifier] pattern [type]
//! pattern         = IDENT | '_' | '(' sep([modifier] (IDENT | '_'), ',') ')'
//! ```
//!
//! The pattern productions stop in front of `:=` / `in` / `,`: the statement or loop that called them
//! decides what must follow.

use ast::{DeclareKind, DeclarePattern, FaultKind, TypeModifier};
use tokenizer::{
    Cursor,
    token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::collections::array::Arr;

use crate::{
    AbortResult, HasCursor, fault_at, is_discard, list,
    support::fault_here,
    ty::{starts_type, ty},
};

/// Consumes an optional `mut` or `const`. Immutable is the default.
pub(crate) fn modifier<F: From<tokenizer::error::TokenFault>>(
    cursor: &mut Cursor<'_, '_, F>,
) -> TypeModifier {
    if cursor.eat(&TokenKind::Keyword(Keyword::Mut)) {
        TypeModifier::Mut
    } else if cursor.eat(&TokenKind::Keyword(Keyword::Const)) {
        TypeModifier::Comptime
    } else {
        TypeModifier::Immut
    }
}

/// Whether a pattern may be followed by a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeAnnotation {
    Allowed,
    Forbidden,
}

/// `[mod] pattern [type]`, as it stands before the `:=` of a declaration.
pub(crate) fn declare_pattern<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<DeclarePattern> {
    pattern(parser, TypeAnnotation::Allowed)
}

/// `[mod] pattern` without a type, for loop bindings (`for index, element in ...`).
pub(crate) fn binding_pattern<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<DeclarePattern> {
    pattern(parser, TypeAnnotation::Forbidden)
}

fn pattern<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    annotation: TypeAnnotation,
) -> AbortResult<DeclarePattern> {
    let modifier = modifier(parser.cursor());
    let kind = match parser.cursor().kind().clone() {
        TokenKind::Ident(ident) => {
            parser.cursor().bump();
            name_kind(ident)
        }
        TokenKind::Symbol(Symbol::RoundOpen) => {
            if modifier != TypeModifier::Immut {
                // `mut (a, b)` is ambiguous about which elements are mutable
                let span = parser.cursor().span();
                let kind = FaultKind::MutOnConstructorPattern;
                return Err(fault_at(parser.cursor(), kind, span));
            }
            tuple(parser)?
        }
        other => {
            let span = parser.cursor().span();
            let kind = FaultKind::ExpectedPatternStart(other.to_string().into());
            return Err(fault_at(parser.cursor(), kind, span));
        }
    };

    let ty = if annotation == TypeAnnotation::Allowed && starts_type(parser.cursor().kind()) {
        Some(ty(parser)?)
    } else {
        None
    };

    Ok(DeclarePattern { kind, ty, modifier })
}

fn name_kind(ident: Ident) -> DeclareKind {
    if is_discard(&ident) {
        DeclareKind::Discard
    } else {
        DeclareKind::Variable(ident)
    }
}

/// `(a, mut b, _)`: every element is a name or `_` with an optional modifier.
fn tuple<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<DeclareKind> {
    let open_span = parser.cursor().span();
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, tuple_element)?;
    if items.is_empty() {
        let kind = FaultKind::EmptyTuplePattern;
        return Err(fault_at(parser.cursor(), kind, open_span));
    }

    Ok(DeclareKind::Tuple(Arr::from_vec(items)))
}

fn tuple_element<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<DeclarePattern> {
    let modifier = modifier(parser.cursor());
    match parser.cursor().kind().clone() {
        TokenKind::Ident(ident) => {
            parser.cursor().bump();
            Ok(DeclarePattern {
                kind: name_kind(ident),
                ty: None,
                modifier,
            })
        }
        TokenKind::Symbol(Symbol::RoundOpen) => {
            Err(fault_here(parser.cursor(), FaultKind::NestedTuplePattern))
        }
        other => {
            let span = parser.cursor().span();
            let kind = FaultKind::ExpectedPatternStart(other.to_string().into());
            Err(fault_at(parser.cursor(), kind, span))
        }
    }
}
