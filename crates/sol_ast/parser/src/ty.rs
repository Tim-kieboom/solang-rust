//! Types (GRAMMAR section 3). One production per rule, all recursive entry points go through `nested`.

use ast::{ArrayKind, Asyncness, GenericTypeKind, Mutable, TupleField, TypeNode, TypeNodeKind};
use tokenizer::token::{Ident, Literal, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{collections::array::Arr, span::Span};

use crate::{
    Abort, AbortResult, FaultKind, HasCursor, fault_at, is_discard, list,
    support::{expect_ident, expect_symbol, fault_here},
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
                    | Symbol::Question
            )
            | TokenKind::Keyword(
                Keyword::Dyn | Keyword::Impl | Keyword::Async | Keyword::Crate | Keyword::Extern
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
    let start = parser.cursor().span();
    let kind = parser.nested(parse_type)?;
    Ok(kind.at(span_from(parser, start)))
}

/// The span from `start` to the end of the last consumed token.
fn span_from<'source, 'sinks, P: HasCursor<'source, 'sinks>>(parser: &mut P, start: Span) -> Span {
    match parser.cursor().prev_span() {
        Some(end) => start.combine(end),
        None => start,
    }
}

fn parse_type<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    match parser.cursor().kind().clone() {
        TokenKind::InternalType(internal) => {
            parser.cursor().bump();
            Ok(TypeNodeKind::Internal(internal))
        }
        TokenKind::Ident(_) if at_weak_type(parser) => weak_type(parser),
        TokenKind::Ident(_) if at_function_type(parser) => function_type(parser, Asyncness::Sync),
        TokenKind::Keyword(Keyword::Async) => async_function_type(parser),
        TokenKind::Keyword(Keyword::Crate | Keyword::Extern) => rooted_type(parser),
        TokenKind::Ident(ident) => {
            parser.cursor().bump();
            named_type(parser, ident)
        }
        TokenKind::Symbol(Symbol::Question) => option(parser),
        TokenKind::Keyword(Keyword::Dyn | Keyword::Impl) => opaque(parser),
        TokenKind::Symbol(Symbol::And) => {
            parser.cursor().bump();
            Ok(reference(parser)?)
        }
        TokenKind::Symbol(Symbol::LogicalAnd) => double_reference(parser),
        TokenKind::Symbol(Symbol::Mul) => {
            parser.cursor().bump();
            Ok(TypeNodeKind::Pointer(Box::new(ty(parser)?)))
        }
        TokenKind::Symbol(Symbol::Pow) => double_pointer(parser),
        TokenKind::Symbol(Symbol::RoundOpen) => tuple(parser),
        TokenKind::Symbol(Symbol::SquareOpen) => array(parser),
        _ => {
            let span = parser.cursor().span();
            Err(fault_at(parser.cursor(), FaultKind::ExpectedType, span))
        }
    }
}

/// `&&T`, at the `&&`: it lexes as one token, a reference to a reference.
#[inline(never)]
fn double_reference<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    let start = parser.cursor().bump().span;
    let inner = reference(parser)?.at(span_from(parser, start));
    Ok(TypeNodeKind::Ref {
        lifetime: None,
        mutable: Mutable::Immut,
        inner: Box::new(inner),
    })
}

/// `**T`, at the `**`: it lexes as one token, a pointer to a pointer.
#[inline(never)]
fn double_pointer<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    let start = parser.cursor().bump().span;
    let inner = TypeNodeKind::Pointer(Box::new(ty(parser)?));
    let inner = inner.at(span_from(parser, start));
    Ok(TypeNodeKind::Pointer(Box::new(inner)))
}

/// A named type with its optional view marker, after the name.
#[inline(never)]
fn named_type<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    name: Ident,
) -> AbortResult<TypeNodeKind> {
    let start = name.span;
    let named = named(parser, name)?;
    let named = named.at(span_from(parser, start));
    view_use(parser, named)
}

/// `crate.a.T`, `crate.this.T` or `extern.name.T` (GRAMMAR 5.43), at the root. The root stays part of the name:
/// it is a keyword, so no package or type can be mistaken for it.
#[inline(never)]
fn rooted_type<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    let root = parser.cursor().bump();
    let mut name = String::from(match root.kind {
        TokenKind::Keyword(Keyword::Crate) => "crate",
        _ => "extern",
    });
    expect_symbol(parser.cursor(), Symbol::Dot)?;
    if name == "crate" && parser.cursor().eat(&TokenKind::Keyword(Keyword::This)) {
        name.push_str(".this");
        expect_symbol(parser.cursor(), Symbol::Dot)?;
    }
    let first = expect_ident(parser.cursor())?;
    let joined = format!("{name}.{}", first.as_str());
    let span = root.span.combine(first.span);
    let name = Ident::new(parser.cursor().factory_mut(), &joined, span);
    named_type(parser, name)
}

/// `Fn(`, `FnMut(` or `FnOnce(` with the `(` touching the name: a function type (GRAMMAR 3.2).
fn at_function_type<'source, 'sinks, P: HasCursor<'source, 'sinks>>(parser: &mut P) -> bool {
    let cursor = parser.cursor();
    let is_fn = matches!(
        cursor.kind(),
        TokenKind::Ident(word) if matches!(word.as_str(), "Fn" | "FnMut" | "FnOnce")
    );
    let name_end = cursor.span().end;
    let open = cursor.nth(1);
    is_fn && open.kind == TokenKind::Symbol(Symbol::RoundOpen) && open.span.start == name_end
}

/// `async Fn(A) R`, at the `async`.
#[inline(never)]
fn async_function_type<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    parser.cursor().bump_keyword(Keyword::Async);
    if !at_function_type(parser) {
        return Err(fault_here(parser.cursor(), FaultKind::ExpectedType));
    }

    function_type(parser, Asyncness::Async)
}

/// `Fn(A, B) [R]`, at the `Fn`. The result type is there when a type starts on the same line.
#[inline(never)]
fn function_type<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    asyncness: Asyncness,
) -> AbortResult<TypeNodeKind> {
    let TokenKind::Ident(word) = parser.cursor().bump().kind else {
        return Err(fault_here(parser.cursor(), FaultKind::ExpectedType));
    };

    let params = list(parser, Symbol::RoundOpen, Symbol::RoundClose, ty)?;
    let cursor = parser.cursor();
    let ret = if !cursor.endline_before() && starts_type(cursor.kind()) {
        Some(Box::new(ty(parser)?))
    } else {
        None
    };

    Ok(TypeNodeKind::Function {
        kind: word.str,
        asyncness,
        params: Arr::from_vec(params),
        ret,
    })
}

/// `weak T` (GOL.md 3): the word `weak` followed, on the same line, by the start of a type. Anything else
/// (`weak` alone, `weak<int>`, `weak.x`) is a type that is called `weak`.
fn at_weak_type<'source, 'sinks, P: HasCursor<'source, 'sinks>>(parser: &mut P) -> bool {
    let cursor = parser.cursor();
    let is_weak = matches!(cursor.kind(), TokenKind::Ident(word) if word.as_str() == "weak");
    if !is_weak || cursor.nth(1).nl_before {
        return false;
    }

    let next = cursor.nth(1).kind.clone();
    starts_type(&next) && !matches!(next, TokenKind::Symbol(Symbol::Lesser))
}

/// `weak T`, at the `weak`. A fault in a sol file, where it still parses.
#[inline(never)]
fn weak_type<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    let word = parser.cursor().bump();
    if parser.language() != ast::Language::Gol {
        let _ = fault_at(
            parser.cursor(),
            FaultKind::GolOnly("weak".into()),
            word.span,
        );
    }

    Ok(TypeNodeKind::Weak(Box::new(ty(parser)?)))
}

/// `?T`, at the `?`.
#[inline(never)]
fn option<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    parser.cursor().bump();
    Ok(TypeNodeKind::Option(Box::new(ty(parser)?)))
}

/// `dyn A + B` or `impl A + B`, at the keyword.
#[inline(never)]
fn opaque<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    let is_dyn = parser.cursor().bump().kind == TokenKind::Keyword(Keyword::Dyn);
    let bounds = bounds(parser)?;
    Ok(if is_dyn {
        TypeNodeKind::Dyn(bounds)
    } else {
        TypeNodeKind::Impl(bounds)
    })
}

/// `bound + bound ...` after `dyn` or `impl`: one or more traits.
pub(crate) fn bounds<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Arr<TypeNode>> {
    let mut bounds = vec![ty(parser)?];
    while parser.cursor().eat_symbol(Symbol::Add) {
        bounds.push(ty(parser)?);
    }

    Ok(Arr::from_vec(bounds))
}

/// After a named type, a view marker (GRAMMAR 3.1): `&`, `&'a` or `&['a, 'b]`.
fn view_use<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    inner: TypeNode,
) -> AbortResult<TypeNodeKind> {
    if !parser.cursor().at_symbol(Symbol::And) {
        return Ok(inner.kind);
    }

    parser.cursor().bump();
    let mut lifetimes = Vec::new();
    if let Some(lifetime) = try_lifetime(parser.cursor()) {
        lifetimes.push(lifetime);
    } else if parser.cursor().at_symbol(Symbol::SquareOpen) {
        lifetimes = list(parser, Symbol::SquareOpen, Symbol::SquareClose, |parser| {
            try_lifetime(parser.cursor())
                .ok_or_else(|| fault_here(parser.cursor(), FaultKind::ExpectedType))
        })?;
    }

    Ok(TypeNodeKind::View {
        inner: Box::new(inner),
        lifetimes: Arr::from_vec(lifetimes),
    })
}

/// After `&`: `[mut] T`.
fn reference<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    let lifetime = try_lifetime(parser.cursor());
    let mutable = Mutable::from_keyword(parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut)));
    let inner = Box::new(ty(parser)?);
    Ok(TypeNodeKind::Ref {
        lifetime,
        mutable,
        inner,
    })
}

/// After the name: `Name` or `Name<args>`.
fn named<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    name: Ident,
) -> AbortResult<TypeNodeKind> {
    let mut name = name;
    // a path: `Ast.File`, `This.Output`. A `.` that touches the next name belongs to the type.
    while parser.cursor().at_symbol(Symbol::Dot) && path_segment_follows(parser.cursor()) {
        parser.cursor().bump();
        let segment = expect_ident(parser.cursor())?;
        let joined = format!("{}.{}", name.as_str(), segment.as_str());
        name = Ident::new(
            parser.cursor().factory_mut(),
            &joined,
            name.span.combine(segment.span),
        );
    }

    if !parser.cursor().at_symbol(Symbol::Lesser) {
        return Ok(TypeNodeKind::Custom(name.str));
    }

    let args = generic_arguments(parser)?;
    let generic = TypeNodeKind::Generic {
        name: name.str.clone(),
        args,
    };
    if !(parser.cursor().at_symbol(Symbol::Dot) && path_segment_follows(parser.cursor())) {
        return Ok(generic);
    }

    member_of_generic(parser, generic, name.span)
}

/// `Map<str, int>.Entry`, at the `.` after the arguments. A function of its own, so that the frames of nested
/// generic types stay small.
#[inline(never)]
fn member_of_generic<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    generic: TypeNodeKind,
    start: Span,
) -> AbortResult<TypeNodeKind> {
    parser.cursor().bump();
    let member = expect_ident(parser.cursor())?;
    if parser.cursor().at_symbol(Symbol::Lesser) {
        let _ = fault_here(parser.cursor(), FaultKind::GenericMemberType);
        generic_arguments(parser)?;
    }
    let owner = generic.at(span_from(parser, start));
    Ok(TypeNodeKind::Member {
        owner: Box::new(owner),
        name: member,
    })
}

/// At a `.` after a type name: whether a name touches it, so the `.` is a path separator and not the `.(` of a cast.
fn path_segment_follows(cursor: &mut crate::FaultCursor) -> bool {
    let dot = cursor.token().clone();
    let next = cursor.nth(1);
    matches!(next.kind, TokenKind::Ident(_)) && next.touches(&dot)
}

/// `Item = T` inside type arguments: binds an associated type. `None` (nothing consumed) when it is not one.
#[inline(never)]
fn type_binding<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> Option<AbortResult<GenericTypeKind>> {
    if !matches!(parser.cursor().kind(), TokenKind::Ident(_))
        || parser.cursor().nth(1).kind != TokenKind::Symbol(Symbol::Assign)
    {
        return None;
    }

    Some(binding_rest(parser))
}

#[inline(never)]
fn binding_rest<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<GenericTypeKind> {
    let name = expect_ident(parser.cursor())?;
    parser.cursor().bump_symbol(Symbol::Assign);
    Ok(GenericTypeKind::Binding {
        name,
        ty: Box::new(ty(parser)?),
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
        if let Some(lifetime) = try_lifetime(parser.cursor()) {
            let span = lifetime.name.span;
            return Err(fault_at(
                parser.cursor(),
                FaultKind::LifetimeInGenerics,
                span,
            ));
        }

        if let Some(binding) = type_binding(parser) {
            return binding;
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
fn tuple<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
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
        return Ok(TypeNodeKind::Tuple(Arr::from_vec(types.collect())));
    }

    let fields = items.into_iter().filter_map(|item| match item {
        TupleItem::Named(field) => Some(field),
        TupleItem::Plain(_) => None,
    });
    Ok(TypeNodeKind::NamedTuple(Arr::from_vec(fields.collect())))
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

/// Whether the length of an array can start with `kind`: a name, a number or a group.
fn starts_length(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident(_)
            | TokenKind::InternalType(_)
            | TokenKind::Literal(_)
            | TokenKind::Keyword(Keyword::Crate | Keyword::Extern)
            | TokenKind::Symbol(Symbol::RoundOpen | Symbol::Sub | Symbol::Not)
    )
}

/// `[3]T`, `[N * 2]T`, `[_]T`, `[..]T`, `[]T`, `[&]T`, `[&mut]T`, `[dyn]T`
fn array<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TypeNodeKind> {
    parser.cursor().bump_symbol(Symbol::SquareOpen);
    let mut lifetime = None;
    let kind = match parser.cursor().kind().clone() {
        TokenKind::Symbol(Symbol::SquareClose) => ArrayKind::NoLen,
        // a number that is all there is between the brackets
        TokenKind::Literal(Literal::Uint(len))
            if parser.cursor().nth(1).kind == TokenKind::Symbol(Symbol::SquareClose) =>
        {
            let Ok(len) = u64::try_from(len) else {
                return Err(fault_here(parser.cursor(), FaultKind::LiteralOutOfRange));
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
        TokenKind::Symbol(Symbol::Range) => {
            parser.cursor().bump();
            ArrayKind::Unsized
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
        kind if starts_length(&kind) => ArrayKind::Computed(parser.array_length()?),
        _ => {
            return Err(fault_here(parser.cursor(), FaultKind::ExpectedArrayLength));
        }
    };

    expect_symbol(parser.cursor(), Symbol::SquareClose)?;
    let element = Box::new(ty(parser)?);
    Ok(TypeNodeKind::Array {
        kind,
        element,
        lifetime,
    })
}
