//! Patterns for declarations and loops (GRAMMAR 4.1 and 5.6).
//!
//! ```text
//! declare_pattern = [modifier] pattern [type]
//! pattern         = IDENT | '_'
//!                 | '(' sep(pattern, ',') ')'                          // tuple
//!                 | UPPER_IDENT '(' ( '..' | sep(pattern, ',') [',' '..'] ) ')'   // tuple struct, variant
//!                 | UPPER_IDENT [generics] '{' sep(IDENT [':' pattern], ',') [',' '..'] '}'   // struct
//!                 | '{' sep(IDENT [':' pattern], ',') [',' '..'] '}'  // named tuple
//! ```
//!
//! A name followed by `(` is a destructure when it starts with an uppercase letter and a variable with a
//! tuple type (`pair (int, int) := ..`) when it starts lowercase (GRAMMAR 6, rule 5). `const` in front
//! keeps the name a variable, so `const ORIGIN (int, int) := ..` stays a typed constant.
//!
//! The pattern productions stop in front of `:=` / `in` / `,`: the statement or loop that called them
//! decides what must follow.

use ast::{DeclareKind, DeclarePattern, FaultKind, FieldPattern, TypeModifier};
use tokenizer::{
    Cursor,
    token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::collections::array::Arr;

use crate::{
    AbortResult, FaultCursor, HasCursor, expect_ident, fault_at, is_discard, list,
    support::fault_here,
    ty::{generic_arguments_type_only, starts_type, ty},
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
    parser.nested(|parser| pattern_inner(parser, annotation))
}

fn pattern_inner<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    annotation: TypeAnnotation,
) -> AbortResult<DeclarePattern> {
    let modifier = modifier(parser.cursor());
    let kind = match parser.cursor().kind().clone() {
        TokenKind::Ident(ident) if constructor_follows(parser.cursor(), &ident, modifier) => {
            reject_modifier(parser, modifier)?;
            parser.cursor().bump();
            constructor(parser, ident)?
        }
        TokenKind::Ident(ident) => {
            parser.cursor().bump();
            name_kind(ident)
        }
        TokenKind::Symbol(Symbol::RoundOpen) => {
            reject_modifier(parser, modifier)?;
            tuple(parser)?
        }
        TokenKind::Symbol(Symbol::CurlyOpen) => {
            reject_modifier(parser, modifier)?;
            let (fields, rest) = field_patterns(parser)?;
            DeclareKind::NamedTuple { fields, rest }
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

/// `mut (a, b)` is ambiguous about which elements are mutable, and `mut Name(..)` likewise.
fn reject_modifier<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    modifier: TypeModifier,
) -> AbortResult<()> {
    if modifier == TypeModifier::Immut {
        return Ok(());
    }

    let span = parser.cursor().span();
    let kind = FaultKind::MutOnConstructorPattern;
    Err(fault_at(parser.cursor(), kind, span))
}

fn name_kind(ident: Ident) -> DeclareKind {
    if is_discard(&ident) {
        DeclareKind::Discard
    } else {
        DeclareKind::Variable(ident)
    }
}

/// An uppercase name followed by `(`, `{` or touching `<`: a destructure, not a variable with a type.
/// The cursor is still on the name.
fn constructor_follows(cursor: &mut FaultCursor, name: &Ident, modifier: TypeModifier) -> bool {
    let starts_uppercase = name.starts_with_capital();
    if !starts_uppercase {
        return false;
    }

    // `const ORIGIN (int, int) := ..` and `mut Counter (int, int) := ..` are variables with a tuple type
    if modifier == TypeModifier::Comptime {
        return false;
    }

    match cursor.nth(1).kind {
        TokenKind::Symbol(Symbol::RoundOpen | Symbol::CurlyOpen) => true,
        TokenKind::Symbol(Symbol::Lesser) => {
            let name = cursor.token().clone();
            cursor.nth(1).touches(&name)
        }
        _ => false,
    }
}

/// After the name: `(..)` tuple struct, `{..}` struct, `<..>{..}` generic struct.
fn constructor<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    name: Ident,
) -> AbortResult<DeclareKind> {
    if parser.cursor().at_symbol(Symbol::RoundOpen) {
        let (fields, rest) = tuple_fields(parser)?;
        return Ok(DeclareKind::TupleStruct { name, fields, rest });
    }

    let generics = if parser.cursor().at_symbol(Symbol::Lesser) {
        generic_arguments_type_only(parser)?
    } else {
        Arr::new()
    };

    let (fields, rest) = field_patterns(parser)?;
    Ok(DeclareKind::Struct {
        name,
        generics,
        fields,
        rest,
    })
}

/// `(a, mut b, _)`: a pattern per element.
fn tuple<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<DeclareKind> {
    let open_span = parser.cursor().span();
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, element)?;
    if items.is_empty() {
        let kind = FaultKind::EmptyTuplePattern;
        return Err(fault_at(parser.cursor(), kind, open_span));
    }

    Ok(DeclareKind::Tuple(Arr::from_vec(items)))
}

fn element<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<DeclarePattern> {
    pattern(parser, TypeAnnotation::Forbidden)
}

/// `(a, b)` or `(a, ..)` or `(..)` after a name. At least one field or the `..`.
fn tuple_fields<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<(Arr<DeclarePattern>, bool)> {
    let open_span = parser.cursor().span();
    let mut rest = false;
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
        if rest {
            return Err(fault_here(parser.cursor(), FaultKind::RestNotLast));
        }

        if parser.cursor().eat_symbol(Symbol::Range) {
            rest = true;
            return Ok(None);
        }

        element(parser).map(Some)
    })?;

    if items.is_empty() {
        let kind = FaultKind::EmptyConstructorPattern;
        return Err(fault_at(parser.cursor(), kind, open_span));
    }

    let fields = items.into_iter().flatten().collect();
    Ok((fields, rest))
}

/// `{a, b: pattern, ..}`, at the `{`.
fn field_patterns<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<(Arr<FieldPattern>, bool)> {
    let open_span = parser.cursor().span();
    let mut rest = false;
    let items = list(parser, Symbol::CurlyOpen, Symbol::CurlyClose, |parser| {
        if rest {
            return Err(fault_here(parser.cursor(), FaultKind::RestNotLast));
        }

        if parser.cursor().eat_symbol(Symbol::Range) {
            rest = true;
            return Ok(None);
        }

        let name = expect_ident(parser.cursor())?;
        let pattern = if parser.cursor().eat_symbol(Symbol::Colon) {
            Some(element(parser)?)
        } else {
            None
        };

        Ok(Some(FieldPattern { name, pattern }))
    })?;

    if items.is_empty() {
        let kind = FaultKind::EmptyConstructorPattern;
        return Err(fault_at(parser.cursor(), kind, open_span));
    }

    let fields = items.into_iter().flatten().collect();
    Ok((fields, rest))
}
