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
    AbortResult, HasCursor, Report, list,
    support::fault_here,
    ty::{starts_type, ty},
};

/// Consumes an optional `mut` or `const`. Immutable is the default.
pub fn modifier<F: From<tokenizer::error::TokenFault>>(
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

/// `[mod] pattern [type]`, as it stands before the `:=` of a declaration.
pub fn declare_pattern<'src, 'a, P: HasCursor<'src, 'a>>(
    parser: &mut P,
) -> AbortResult<DeclarePattern> {
    pattern(parser, true)
}

/// `[mod] pattern` without a type, for loop bindings (`for index, element in ...`).
pub fn binding_pattern<'src, 'a, P: HasCursor<'src, 'a>>(
    parser: &mut P,
) -> AbortResult<DeclarePattern> {
    pattern(parser, false)
}

fn pattern<'src, 'a, P: HasCursor<'src, 'a>>(
    parser: &mut P,
    allow_type: bool,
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
                return Err(parser.cursor().faults_mut().error(kind, span));
            }
            tuple(parser)?
        }
        other => {
            let span = parser.cursor().span();
            let kind = FaultKind::ExpectedPatternStart(other.to_string().into());
            return Err(parser.cursor().faults_mut().error(kind, span));
        }
    };

    let ty = if allow_type && starts_type(parser.cursor().kind()) {
        Some(ty(parser)?)
    } else {
        None
    };

    Ok(DeclarePattern { kind, ty, modifier })
}

fn name_kind(ident: Ident) -> DeclareKind {
    if ident.as_str() == "_" {
        DeclareKind::Discard
    } else {
        DeclareKind::Variable(ident)
    }
}

/// `(a, mut b, _)`: every element is a name or `_` with an optional modifier.
fn tuple<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P) -> AbortResult<DeclareKind> {
    let open_span = parser.cursor().span();
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, tuple_element)?;
    if items.is_empty() {
        let kind = FaultKind::EmptyTuplePattern;
        return Err(parser.cursor().faults_mut().error(kind, open_span));
    }

    Ok(DeclareKind::Tuple(Arr::from_vec(items)))
}

fn tuple_element<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P) -> AbortResult<DeclarePattern> {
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
            Err(parser.cursor().faults_mut().error(kind, span))
        }
    }
}
