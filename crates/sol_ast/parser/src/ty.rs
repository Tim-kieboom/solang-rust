//! Types (GRAMMAR section 3). One production per rule, all recursive entry points go through `nested`.

use ast::{ArrayKind, FaultKind, GenericTypeKind, Lifetime, TupleField, TypeNode};
use tokenizer::token::{Ident, Literal, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::collections::array::Arr;

use crate::{
    Abort, AbortResult, HasCursor, fault_at, is_discard, list,
    support::{expect_symbol, fault_here},
    try_lifetime,
};

/// Whether `kind` can start a type. Used by productions where a type is optional (`a int := 1`).
pub(crate) fn starts_type(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident(_)
            | TokenKind::InternalType(_)
            | TokenKind::Symbol(
                Symbol::And
                    | Symbol::LogicalAnd
                    | Symbol::Mul
                    | Symbol::Pow
                    | Symbol::RoundOpen
                    | Symbol::SquareOpen
            )
    )
}

/// Parses one type. Records one fault and returns `Abort` when there is none.
///
/// Spacing inside type arguments is free (`Map< str, int >`): in type position there is no comparison.
/// The closing `>>` of nested arguments is split by the cursor.
pub(crate) fn ty<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNode> {
    parser.nested(parse_type)
}

fn parse_type<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNode> {
    match parser.cursor().kind().clone() {
        TokenKind::InternalType(internal) => {
            parser.cursor().bump();
            Ok(TypeNode::Internal(internal))
        }
        TokenKind::Ident(ident) => {
            parser.cursor().bump();
            named(parser, ident)
        }
        TokenKind::Symbol(Symbol::And) => {
            parser.cursor().bump();
            Ok(reference(parser)?)
        }
        // `&&T` lexes as one token: a reference to a reference
        TokenKind::Symbol(Symbol::LogicalAnd) => {
            parser.cursor().bump();
            let inner = reference(parser)?;
            Ok(TypeNode::Ref {
                lifetime: None,
                mutable: false,
                inner: Box::new(inner),
            })
        }
        TokenKind::Symbol(Symbol::Mul) => {
            parser.cursor().bump();
            Ok(TypeNode::Pointer(Box::new(ty(parser)?)))
        }
        // `**T` lexes as one token: a pointer to a pointer
        TokenKind::Symbol(Symbol::Pow) => {
            parser.cursor().bump();
            let inner = TypeNode::Pointer(Box::new(ty(parser)?));
            Ok(TypeNode::Pointer(Box::new(inner)))
        }
        TokenKind::Symbol(Symbol::RoundOpen) => tuple(parser),
        TokenKind::Symbol(Symbol::SquareOpen) => array(parser),
        _ => {
            let span = parser.cursor().span();
            Err(fault_at(parser.cursor(), FaultKind::ExpectedType, span))
        }
    }
}

/// After `&`: `[mut] T`.
fn reference<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNode> {
    let lifetime = try_lifetime(parser.cursor());
    let mutable = parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut));
    let inner = Box::new(ty(parser)?);
    Ok(TypeNode::Ref {
        lifetime,
        mutable,
        inner,
    })
}

/// After the name: `Name` or `Name<args>`.
fn named<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    name: Ident,
) -> AbortResult<TypeNode> {
    if !parser.cursor().at_symbol(Symbol::Lesser) {
        return Ok(TypeNode::Custom(name.str));
    }

    let args = generic_arguments(parser)?;
    Ok(TypeNode::Generic {
        name: name.str,
        args,
    })
}

/// `<type, type, ...>`, at the `<`. At least one type.
pub(crate) fn generic_arguments_type_only<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Arr<TypeNode>> {
    let args_span = parser.cursor().span();
    let args = list(parser, Symbol::Lesser, Symbol::Greater, ty)?;
    if args.is_empty() {
        let kind = FaultKind::EmptyTypeArguments;
        return Err(fault_at(parser.cursor(), kind, args_span));
    }

    Ok(Arr::from_vec(args))
}

/// `<type, type, ...>`, at the `<`. At least one type.
pub(crate) fn generic_arguments<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Arr<GenericTypeKind>> {
    let args_span = parser.cursor().span();
    let args = list(parser, Symbol::Lesser, Symbol::Greater, |parser| {
        if let TokenKind::Lifetime(lifetime) = parser.cursor().kind() {
            let lifetime = lifetime.clone();
            parser.cursor().bump();
            return Ok(GenericTypeKind::Lifetime(Lifetime::new(lifetime)));
        }

        Ok(GenericTypeKind::Type(ty(parser)?))
    })?;

    if args.is_empty() {
        let kind = FaultKind::EmptyTypeArguments;
        return Err(fault_at(parser.cursor(), kind, args_span));
    }

    Ok(Arr::from_vec(args))
}

enum TupleItem {
    Plain(TypeNode),
    Named(TupleField),
}

/// `(int, str)` or `(id int, name str)`. All items are named or none is.
fn tuple<'source, 'sinks, P: HasCursor<'source, 'sinks>>(parser: &mut P) -> AbortResult<TypeNode> {
    let open_span = parser.cursor().span();
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, tuple_item)?;
    if items.is_empty() {
        // there is no spelling `()`, the unit type is `none`
        let kind = FaultKind::UnitIsNotAType;
        return Err(fault_at(parser.cursor(), kind, open_span));
    }

    let named_count = items
        .iter()
        .filter(|item| matches!(item, TupleItem::Named(_)))
        .count();
    if named_count != 0 && named_count != items.len() {
        let kind = FaultKind::MixedTupleTypeNames;
        return Err(fault_at(parser.cursor(), kind, open_span));
    }

    if named_count == 0 {
        let types = items.into_iter().filter_map(|item| match item {
            TupleItem::Plain(ty) => Some(ty),
            TupleItem::Named(_) => None,
        });
        return Ok(TypeNode::Tuple(Arr::from_vec(types.collect())));
    }

    let fields = items.into_iter().filter_map(|item| match item {
        TupleItem::Named(field) => Some(field),
        TupleItem::Plain(_) => None,
    });
    Ok(TypeNode::NamedTuple(Arr::from_vec(fields.collect())))
}

/// `type` or `IDENT type`: an identifier directly followed by something that starts a type is a name.
fn tuple_item<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TupleItem> {
    let cursor = parser.cursor();
    let is_named = matches!(cursor.kind(), TokenKind::Ident(_)) && starts_type(&cursor.nth(1).kind);
    if !is_named {
        return Ok(TupleItem::Plain(ty(parser)?));
    }

    let TokenKind::Ident(name) = parser.cursor().bump().kind else {
        return Err(Abort);
    };
    let ty = ty(parser)?;
    Ok(TupleItem::Named(TupleField { name, ty }))
}

/// `[3]T`, `[_]T`, `[]T`, `[&]T`, `[&mut]T`, `[dyn]T`
fn array<'source, 'sinks, P: HasCursor<'source, 'sinks>>(parser: &mut P) -> AbortResult<TypeNode> {
    parser.cursor().bump(); // `[`
    let mut lifetime = None;
    let kind = match parser.cursor().kind().clone() {
        TokenKind::Symbol(Symbol::SquareClose) => ArrayKind::NoLen,
        TokenKind::Literal(Literal::Uint(len)) => {
            let Ok(len) = u64::try_from(len) else {
                return Err(fault_here(parser.cursor(), FaultKind::IntegerOutOfRange));
            };
            parser.cursor().bump();
            ArrayKind::Fixed(len)
        }
        TokenKind::Ident(ident) if is_discard(&ident) => {
            parser.cursor().bump();
            ArrayKind::Inferred
        }
        TokenKind::Keyword(Keyword::Dyn) => {
            parser.cursor().bump();
            ArrayKind::Dynamic
        }
        TokenKind::Symbol(Symbol::And) => {
            parser.cursor().bump();
            lifetime = try_lifetime(parser.cursor());
            if parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut)) {
                ArrayKind::MutRefSlice
            } else {
                ArrayKind::RefSlice
            }
        }
        _ => {
            return Err(fault_here(parser.cursor(), FaultKind::ExpectedArrayLength));
        }
    };

    expect_symbol(parser.cursor(), Symbol::SquareClose)?;
    let element = Box::new(ty(parser)?);
    Ok(TypeNode::Array {
        kind,
        element,
        lifetime,
    })
}
