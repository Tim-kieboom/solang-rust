//! Patterns for declarations and loops (GRAMMAR 4.1 and 5.6).
//!
//! ```text
//! declare_pattern = [modifier] pattern [type]
//! pattern         = IDENT | '_'
//!                 | '(' sep(pattern, ',') ')'                                   // tuple
//!                 | '(' sep(IDENT ':' [pattern], ',') [',' '..'] ')'            // named tuple: `(id:, name: n)`
//!                 | UPPER_IDENT [generics] '(' ( '..' | sep(field, ',') [',' '..'] ) ')'   // `Run(result:, ..)`, `Pair(a, b)`
//! field           = pattern | IDENT ':' [pattern]
//! ```
//!
//! A leading `{` is never a pattern: at the start of a statement it is a block (GRAMMAR 6, rule 7).
//!
//! A name followed by `(` is a destructure when it starts with an uppercase letter and a variable with a
//! tuple type (`pair (int, int) := ..`) when it starts lowercase (GRAMMAR 6, rule 5). `const` in front
//! keeps the name a variable, so `const ORIGIN (int, int) := ..` stays a typed constant.
//!
//! The pattern productions stop in front of `:=` / `in` / `,`: the statement or loop that called them
//! decides what must follow.

use ast::{DeclareKind, DeclarePattern, FaultKind, FieldPattern, RestMarker, TypeModifier};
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
            tuple_or_named_tuple(parser)?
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
        TokenKind::Symbol(Symbol::RoundOpen) => true,
        TokenKind::Symbol(Symbol::Lesser) => {
            let name = cursor.token().clone();
            cursor.nth(1).touches(&name)
        }
        _ => false,
    }
}

/// After the name: `(fields)` or `<..>(fields)`. A field is named (`name:`, `name: pattern`) or positional.
fn constructor<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    name: Ident,
) -> AbortResult<DeclareKind> {
    let generics = if parser.cursor().at_symbol(Symbol::Lesser) {
        generic_arguments_type_only(parser)?
    } else {
        Arr::new()
    };

    let (fields, rest) = field_patterns(parser, FieldNames::Optional)?;
    Ok(DeclareKind::Constructor {
        name,
        generics,
        fields,
        rest: RestMarker::from_present(rest),
    })
}

/// `(a, mut b, _)` is a tuple, `(id:, name: n)` a named tuple: it starts with `IDENT ':'` (GRAMMAR 5.6).
fn tuple_or_named_tuple<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<DeclareKind> {
    let cursor = parser.cursor();
    let named = matches!(cursor.nth(1).kind, TokenKind::Ident(_))
        && cursor.nth(2).kind == TokenKind::Symbol(Symbol::Colon);
    if !named {
        return tuple(parser);
    }

    let (fields, rest) = field_patterns(parser, FieldNames::Required)?;
    Ok(DeclareKind::NamedTuple {
        fields,
        rest: RestMarker::from_present(rest),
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

/// Whether a field has to start with `name:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldNames {
    /// a constructor: `Run(result:, ..)` or `Pair(a, b)`
    Optional,
    /// a named tuple: `(id:, name: n)`
    Required,
}

/// `(a, name:, other: pattern, ..)`, at the `(`. At least one field or the `..`.
fn field_patterns<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    names: FieldNames,
) -> AbortResult<(Arr<FieldPattern>, bool)> {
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

        field(parser, names).map(Some)
    })?;

    if items.is_empty() {
        let kind = FaultKind::EmptyConstructorPattern;
        return Err(fault_at(parser.cursor(), kind, open_span));
    }

    let fields = items.into_iter().flatten().collect();
    Ok((fields, rest))
}

/// `pattern`, `name:` or `name: pattern`.
fn field<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    names: FieldNames,
) -> AbortResult<FieldPattern> {
    let cursor = parser.cursor();
    let named = matches!(cursor.kind(), TokenKind::Ident(_))
        && cursor.nth(1).kind == TokenKind::Symbol(Symbol::Colon);
    if !named {
        if names == FieldNames::Required {
            return Err(fault_here(parser.cursor(), FaultKind::PositionalAfterNamed));
        }

        let pattern = Some(element(parser)?);
        return Ok(FieldPattern {
            name: None,
            pattern,
        });
    }

    let name = expect_ident(parser.cursor())?;
    parser.cursor().bump_symbol(Symbol::Colon);
    let cursor = parser.cursor();
    let bare = cursor.at_symbol(Symbol::Comma) || cursor.at_symbol(Symbol::RoundClose);
    let pattern = if bare { None } else { Some(element(parser)?) };
    Ok(FieldPattern {
        name: Some(name),
        pattern,
    })
}
