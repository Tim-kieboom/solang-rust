//! `struct` and `enum` (GRAMMAR 2.6 - 2.8), with their optional method block (`)::{ ... }`).
//!
//! Each parser returns the declaration statement followed by the methods of its block.

use crate::support::recover_statement;
use ast::{
    AliasKind, EnumDeclaration, EnumVariant, GenericType, GenericTypeKind, Invariant,
    InvariantKind, Law, LifetimeParameter, PayloadItem, Spanned, StatementId, StatementKind,
    StatementTag, StructDeclaration, StructField, TraitAssociatedType, TraitDeclaration,
    TraitMethod, TupleField, TypeAliasDeclaration, TypeModifier, TypeNode, TypeNodeKind,
    VariantKind, ViewKind, Visibility,
};
use std::sync::Arc;

use faults::{Faultable, Fix, FixSafety};
use tokenizer::token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::Span,
};

use crate::{
    Abort, AbortResult, Fault, FaultCursor, FaultKind, Place, Progress, Scope, StatementHost,
    expect_ident, expect_symbol, expression, fault_at, fault_here, finish_statement,
    function_modifier, generics_definition,
    item::function::{
        associated_constant, at_associated_constant, function_safety, parameter, signature_rest,
        span_since,
    },
    leading_attributes, list, method_block_body, report_unplaced, starts_type,
    statement::{arrow_body, block},
    try_lifetime, ty, visibility, visibility_restriction,
};

/// The type a block of member types belongs to (GRAMMAR 2.11).
pub(crate) struct Owner {
    /// `Map<K, V>`, as its methods name it
    receiver: TypeNode,
    generics: Vec<GenericType>,
}

impl Owner {
    fn new(name: &Ident, generics: &[GenericType]) -> Self {
        let arguments: Vec<_> = generics
            .iter()
            .map(|GenericType { name, .. }| {
                GenericTypeKind::Type(TypeNodeKind::Custom(name.str.clone()).at(name.span))
            })
            .collect();
        let receiver = if arguments.is_empty() {
            TypeNodeKind::Custom(name.str.clone())
        } else {
            TypeNodeKind::Generic {
                name: name.str.clone(),
                args: Arr::from_vec(arguments),
            }
        };
        Self {
            receiver: receiver.at(name.span),
            generics: generics.to_vec(),
        }
    }

    /// `MyMap.Entry`, or `Map<K, V>.Entry`.
    fn member(&self, member: &Ident) -> TypeNode {
        let kind = match &self.receiver.kind {
            TypeNodeKind::Custom(owner) => {
                let joined = format!("{}.{}", &**owner, member.as_str());
                TypeNodeKind::Custom(SharedStr::new(&joined))
            }
            _ => TypeNodeKind::Member {
                owner: Box::new(self.receiver.clone()),
                name: member.clone(),
            },
        };
        kind.at(member.span)
    }
}

/// The type parameters of a declaration: its own, or those of its owner for a member type, which has no others.
fn own_generics<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    member_of: Option<&Owner>,
) -> AbortResult<Vec<GenericType>> {
    let span = parser.cursor().span();
    let generics = generics_definition(parser)?;
    if member_of.is_none() {
        return Ok(generics);
    }
    if !generics.is_empty() {
        let _ = fault_at(parser.cursor(), FaultKind::GenericMemberType, span);
    }
    Ok(Vec::new())
}

/// Whether a `struct`, `enum` or `type` declaration starts here, after its visibility.
pub(crate) fn at_member_type(cursor: &mut crate::FaultCursor) -> Option<Keyword> {
    let mut at = 0;
    if matches!(cursor.kind(), TokenKind::Keyword(Keyword::Pub)) {
        at = 1;
        if matches!(cursor.nth(1).kind, TokenKind::Symbol(Symbol::RoundOpen)) {
            at = 4;
        }
    }
    if matches!(&cursor.nth(at).kind, TokenKind::Ident(word) if word.as_str() == "shared") {
        at += 1;
    }
    match cursor.nth(at).kind {
        TokenKind::Keyword(keyword @ (Keyword::Struct | Keyword::Enum | Keyword::Type)) => {
            Some(keyword)
        }
        _ => None,
    }
}

/// A member type of `owner` with its methods, at its first token. The declaration is wrapped, so that it is
/// not taken for an item of the package.
pub(crate) fn member_type<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    keyword: Keyword,
    owner: &Owner,
    attributes: Vec<ast::Attribute>,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    let start = parser.cursor().span();
    let index = statements.len();
    match keyword {
        Keyword::Struct => struct_in(parser, statements, Some(owner))?,
        Keyword::Enum => enum_in(parser, statements, Some(owner))?,
        _ => type_in(parser, statements, Some(owner))?,
    }

    let Some(item) = statements.get(index).copied() else {
        return Ok(());
    };
    if !parser.add_attributes(item, attributes.clone()) {
        report_unplaced(parser, &attributes);
    }
    let kind = StatementKind::MemberType {
        owner: owner.receiver.clone(),
        generics: Arr::from_vec(owner.generics.clone()),
        item,
    };
    statements[index] = parser.alloc_statement(Spanned::new(kind, start));
    Ok(())
}

/// `[vis] struct Name [<generics>] ( fields ) [:: { methods }]`, at `pub` or `struct`.
pub(crate) fn struct_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    struct_in(parser, statements, None)
}

fn struct_in<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
    member_of: Option<&Owner>,
) -> AbortResult {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    modifiers(parser.cursor(), StatementTag::Struct);
    let semantics = semantics_word(parser);
    parser.cursor().bump_keyword(Keyword::Struct);
    let name = expect_ident(parser.cursor())?;
    let generics = own_generics(parser, member_of)?;
    let (view, lifetimes) = view_definition(parser)?;
    let fields = list(parser, Symbol::RoundOpen, Symbol::RoundClose, struct_field)?;
    let tail = declaration_tail(parser)?;

    let owner = Owner::new(&name, &generics);
    let receiver = match member_of {
        Some(member_of) => member_of.member(&name),
        None => owner.receiver.clone(),
    };

    let invariants = if tail.invariants.is_empty() {
        Invariants::None
    } else {
        Invariants::Some
    };
    let kind = StatementKind::Struct(StructDeclaration {
        attributes: Arr::new(),
        visibility,
        semantics,
        name,
        lifetimes: Arr::from_vec(lifetimes),
        generics: Arr::from_vec(generics),
        view,
        fields: Arr::from_vec(fields),
        holds: Arr::from_vec(tail.holds),
        invariants: Arr::from_vec(tail.invariants),
    });
    let declaring = match member_of {
        Some(_) => None,
        None => Some(&owner),
    };
    finish_declaration(
        parser, start, kind, &receiver, declaring, statements, invariants,
    )
}

/// The `shared` of `shared struct` and `shared enum` (GOL.md 3), consumed when it is there: `Shared`, else
/// `Value`. A fault in a sol file, where the declaration still parses.
fn semantics_word<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> ast::Semantics {
    let cursor = parser.cursor();
    let at_shared = matches!(cursor.kind(), TokenKind::Ident(word) if word.as_str() == "shared")
        && matches!(
            cursor.nth(1).kind,
            TokenKind::Keyword(Keyword::Struct | Keyword::Enum)
        );
    if !at_shared {
        return ast::Semantics::Value;
    }

    let span = cursor.bump().span;
    if parser.language() != ast::Language::Gol {
        let _ = fault_at(parser.cursor(), FaultKind::GolOnly("shared".into()), span);
    }

    ast::Semantics::Shared
}

/// `[vis] enum Name [as type] ( Variant [= value], ... ) [:: { methods }]`, at `pub` or `enum`.
pub(crate) fn enum_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    enum_in(parser, statements, None)
}

fn enum_in<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
    member_of: Option<&Owner>,
) -> AbortResult {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    modifiers(parser.cursor(), StatementTag::Enum);
    let semantics = semantics_word(parser);
    parser.cursor().bump_keyword(Keyword::Enum);
    let name = expect_ident(parser.cursor())?;
    let generics = own_generics(parser, member_of)?;
    let (view, lifetimes) = view_definition(parser)?;
    let representation = if parser.cursor().eat(&TokenKind::Keyword(Keyword::As)) {
        Some(ty(parser)?)
    } else {
        None
    };

    let variants = list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
        let attributes = Arr::from_vec(leading_attributes(parser)?);
        let name = expect_ident(parser.cursor())?;
        let kind = enum_payload(parser)?;
        let value = if parser.cursor().eat_symbol(Symbol::Assign) {
            Some(expression(parser)?)
        } else {
            None
        };
        Ok(EnumVariant {
            attributes,
            name,
            kind,
            value,
        })
    })?;

    let tail = declaration_tail(parser)?;
    let owner = Owner::new(&name, &generics);
    let receiver = match member_of {
        Some(member_of) => member_of.member(&name),
        None => owner.receiver.clone(),
    };
    let invariants = if tail.invariants.is_empty() {
        Invariants::None
    } else {
        Invariants::Some
    };
    let kind = StatementKind::Enum(EnumDeclaration {
        attributes: Arr::new(),
        visibility,
        semantics,
        name,
        lifetimes: Arr::from_vec(lifetimes),
        generics: Arr::from_vec(generics),
        view,
        representation,
        variants: Arr::from_vec(variants),
        holds: Arr::from_vec(tail.holds),
        invariants: Arr::from_vec(tail.invariants),
    });
    let declaring = match member_of {
        Some(_) => None,
        None => Some(&owner),
    };
    finish_declaration(
        parser, start, kind, &receiver, declaring, statements, invariants,
    )
}
/// The payload of an enum variant (GRAMMAR 2.7), at the token after its name: nothing, `(types)` or
/// `(name type, ..)`. An item is a field when an identifier is followed by something that starts a type;
/// a variant names all its fields or none.
fn enum_payload<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<VariantKind> {
    let cursor = parser.cursor();
    if cursor.endline_before() || !cursor.at_symbol(Symbol::RoundOpen) {
        return Ok(VariantKind::Unit);
    }

    let open_span = cursor.span();
    enum Item {
        Plain(PayloadItem),
        Named(TupleField),
    }

    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
        let attributes = Arr::from_vec(leading_attributes(parser)?);
        let cursor = parser.cursor();
        // a `(` or `&` that touches the name belongs to a type: `Fn(int)`, `Lexer&`
        let first = cursor.nth(0).clone();
        let second = cursor.nth(1).clone();
        let is_named = matches!(first.kind, TokenKind::Ident(_))
            && starts_type(&second.kind)
            && !(second.touches(&first)
                && matches!(
                    second.kind,
                    TokenKind::Symbol(Symbol::RoundOpen | Symbol::And)
                ));
        if !is_named {
            let ty = ty(parser)?;
            return Ok(Item::Plain(PayloadItem { attributes, ty }));
        }

        if !attributes.is_empty() {
            return Err(fault_here(
                parser.cursor(),
                FaultKind::NamedPayloadAttribute,
            ));
        }

        let name = expect_ident(parser.cursor())?;
        Ok(Item::Named(TupleField {
            name,
            ty: ty(parser)?,
        }))
    })?;

    let named = items
        .iter()
        .filter(|item| matches!(item, Item::Named(_)))
        .count();
    if named != 0 && named != items.len() {
        let kind = FaultKind::MixedPayloadFields;
        return Err(fault_at(parser.cursor(), kind, open_span));
    }

    if named == 0 {
        let types = items.into_iter().filter_map(|item| match item {
            Item::Plain(item) => Some(item),
            Item::Named(_) => None,
        });
        return Ok(VariantKind::Tuple(Arr::from_vec(types.collect())));
    }

    let fields = items.into_iter().filter_map(|item| match item {
        Item::Named(field) => Some(field),
        Item::Plain(_) => None,
    });
    Ok(VariantKind::Named(Arr::from_vec(fields.collect())))
}

/// What stands between the `)` of a struct or enum and its method block: `holds fs, clock` and
/// `invariant cond` clauses (GRAMMAR 11.2 and 10.4, proposals).
#[derive(Default)]
struct DeclarationTail {
    holds: Vec<Ident>,
    invariants: Vec<Invariant>,
}

fn declaration_tail<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<DeclarationTail> {
    let mut tail = DeclarationTail::default();
    if contextual_word(parser.cursor(), "holds") && !parser.cursor().endline_before() {
        parser.cursor().bump();
        loop {
            tail.holds.push(expect_ident(parser.cursor())?);
            if !parser.cursor().eat_symbol(Symbol::Comma) {
                break;
            }
        }
    }

    while contextual_word(parser.cursor(), "invariant") {
        parser.cursor().bump();
        let test_only = parser.cursor().at_symbol(Symbol::Dot)
            && matches!(&parser.cursor().nth(1).kind, TokenKind::Ident(word) if word.as_str() == "test");
        if test_only {
            parser.cursor().bump_symbol(Symbol::Dot);
            parser.cursor().bump(); // `test`
        }

        // no block follows an invariant, so a variant block (`.Some{..}`) belongs to it
        let condition = parser.with_place(Place::Body, expression)?;
        tail.invariants.push(Invariant {
            kind: if test_only {
                InvariantKind::TestOnly
            } else {
                InvariantKind::Always
            },
            condition,
        });
    }

    Ok(tail)
}

/// The cursor is on the identifier `word` and what follows is not a call, label or assignment: a contextual
/// keyword.
fn contextual_word(cursor: &mut crate::FaultCursor, word: &str) -> bool {
    matches!(cursor.kind(), TokenKind::Ident(name) if name.as_str() == word)
        && !matches!(
            cursor.nth(1).kind,
            TokenKind::Symbol(Symbol::RoundOpen | Symbol::Colon | Symbol::Declare | Symbol::Assign)
        )
}

/// The `&` of a view type after its name and generics, with its named lifetimes: `&` or `&['a, 'b: 'a]`
/// (GRAMMAR 3.1). `(false, [])` when there is no `&`.
fn view_definition<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<(ViewKind, Vec<LifetimeParameter>)> {
    if !parser.cursor().eat_symbol(Symbol::And) {
        return Ok((ViewKind::Plain, vec![]));
    }

    if !parser.cursor().at_symbol(Symbol::SquareOpen) {
        return Ok((ViewKind::View, vec![]));
    }

    let lifetimes = list(parser, Symbol::SquareOpen, Symbol::SquareClose, |parser| {
        let Some(lifetime) = try_lifetime(parser.cursor()) else {
            return Err(fault_here(parser.cursor(), FaultKind::ExpectedLifetime));
        };

        if lifetime.is_static() {
            let kind = FaultKind::StaticLifetimeDeclared;
            return Err(fault_at(parser.cursor(), kind, lifetime.name.span));
        }

        let mut outlives = vec![];
        if parser.cursor().eat_symbol(Symbol::Colon) {
            loop {
                let Some(outlived) = try_lifetime(parser.cursor()) else {
                    return Err(fault_here(parser.cursor(), FaultKind::ExpectedLifetime));
                };

                outlives.push(outlived);
                if !parser.cursor().eat_symbol(Symbol::Add) {
                    break;
                }
            }
        }

        Ok(LifetimeParameter {
            lifetime,
            outlives: Arr::from_vec(outlives),
        })
    })?;

    Ok((ViewKind::View, lifetimes))
}

/// `[vis] type Name [<generics>] := [distinct] type [limit range]`, at `pub` or `type` (GRAMMAR 2.10).
pub(crate) fn type_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    type_in(parser, statements, None)
}

fn type_in<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
    member_of: Option<&Owner>,
) -> AbortResult {
    let start = parser.cursor().span();
    let declared = visibility(parser.cursor())?;
    modifiers(parser.cursor(), StatementTag::TypeAlias);
    parser.cursor().bump_keyword(Keyword::Type);
    let name = expect_ident(parser.cursor())?;
    let generics = own_generics(parser, member_of)?;
    let (view, lifetimes) = view_definition(parser)?;
    expect_symbol(parser.cursor(), Symbol::Declare)?;
    let alias = if parser.cursor().eat(&TokenKind::Keyword(Keyword::Distinct)) {
        AliasKind::Distinct
    } else {
        AliasKind::Alias
    };
    let base_at = parser.cursor().span();
    let base_visibility = visibility(parser.cursor())?;
    let aliased = ty(parser)?;
    let limit = if parser.cursor().eat(&TokenKind::Keyword(Keyword::Limit)) {
        Some(expression(parser)?)
    } else {
        None
    };

    // only a `distinct` type without a limit has a cast from its base to say who may write it (GRAMMAR 2.10)
    if base_visibility != Visibility::Private && (!alias.is_distinct() || limit.is_some()) {
        let what = "a type without a cast from its base".into();
        let _ = fault_at(
            parser.cursor(),
            FaultKind::VisibilityNotAllowed(what),
            base_at,
        );
    }

    finish_statement(parser.cursor())?;
    let declaration = TypeAliasDeclaration {
        attributes: Arr::new(),
        visibility: declared,
        name,
        lifetimes: Arr::from_vec(lifetimes),
        generics: Arr::from_vec(generics),
        view,
        alias,
        base_visibility,
        ty: aliased,
        limit,
    };

    let span = span_since(parser, start);
    let alias = Spanned::new(StatementKind::TypeAlias(declaration), span);
    statements.push(parser.alloc_statement(alias));
    Ok(())
}

/// `[vis] trait Name { methods }`, at `pub` or `trait`. A method is a signature, optionally with a default
/// body; each one ends at a newline or `;`. A method that fails is skipped, the others are kept.
pub(crate) fn trait_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    modifiers(parser.cursor(), StatementTag::Trait);
    parser.cursor().bump_keyword(Keyword::Trait);
    let name = expect_ident(parser.cursor())?;
    let receiver = TypeNodeKind::Custom(name.str.clone()).at(name.span);
    let generics = generics_definition(parser)?;
    let supertraits = if parser.cursor().eat_symbol(Symbol::Colon) {
        crate::ty::bounds(parser)?
    } else {
        Arr::new()
    };
    expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;

    let mut associated_types = vec![];
    let mut methods = vec![];
    let mut laws = vec![];
    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        if cursor.at_endfile() || cursor.at_symbol(Symbol::CurlyClose) {
            break;
        }

        let position = cursor.position();
        if at_law(parser.cursor()) {
            match law(parser) {
                Ok(item) => laws.push(item),
                Err(Abort) => recover_statement(parser.cursor(), Scope::Block, position),
            }
        } else if parser.cursor().at(&TokenKind::Keyword(Keyword::Type)) {
            match trait_associated_type(parser) {
                Ok(item) => associated_types.push(item),
                Err(Abort) => recover_statement(parser.cursor(), Scope::Block, position),
            }
        } else if at_associated_constant(parser.cursor()) {
            match associated_constant(parser) {
                Ok((signature, body)) => methods.push(TraitMethod {
                    signature: Arc::new(signature),
                    body,
                }),
                Err(Abort) => recover_statement(parser.cursor(), Scope::Block, position),
            }
        } else {
            match trait_method(parser, &receiver) {
                Ok(method) => methods.push(method),
                Err(Abort) => recover_statement(parser.cursor(), Scope::Block, position),
            }
        }

        progress.ensure(parser.cursor());
    }

    expect_symbol(parser.cursor(), Symbol::CurlyClose)?;
    finish_statement(parser.cursor())?;

    let span = span_since(parser, start);
    let declaration = TraitDeclaration {
        attributes: Arr::new(),
        visibility,
        name,
        generics: Arr::from_vec(generics),
        supertraits,
        associated_types: Arr::from_vec(associated_types),
        methods: Arr::from_vec(methods),
        laws: Arr::from_vec(laws),
    };

    let trait_ = Spanned::new(StatementKind::Trait(declaration), span);
    statements.push(parser.alloc_statement(trait_));
    Ok(())
}

/// `type Name [: bounds] [:= default]`, at the `type`.
fn trait_associated_type<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<TraitAssociatedType> {
    parser.cursor().bump_keyword(Keyword::Type);
    let name = expect_ident(parser.cursor())?;
    let bounds = if parser.cursor().eat_symbol(Symbol::Colon) {
        crate::ty::bounds(parser)?
    } else {
        Arr::new()
    };
    let default = if parser.cursor().eat_symbol(Symbol::Declare) {
        Some(ty(parser)?)
    } else {
        None
    };
    finish_statement(parser.cursor())?;
    Ok(TraitAssociatedType {
        name,
        bounds,
        default,
    })
}

/// `[vis] ['mut' ['(' 'crate' ')']] name type [= default]`; `mut` alone is `Visibility::Pub`, "wherever it is
/// readable"
fn struct_field<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StructField> {
    let attributes = Arr::from_vec(leading_attributes(parser)?);
    let read_start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    let write_start = parser.cursor().span();
    let write_visibility = if parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut)) {
        visibility_restriction(parser.cursor())?.unwrap_or(Visibility::Pub)
    } else {
        Visibility::Private
    };
    let write_end = parser.cursor().span();
    match (visibility, write_visibility) {
        (Visibility::PubCrate, Visibility::PubCrate) => {
            redundant_visibility(parser.cursor(), read_start, write_start);
        }
        (Visibility::Private, Visibility::Pub) => {
            redundant_visibility(parser.cursor(), write_start, write_end);
        }
        _ => (),
    }

    let name = expect_ident(parser.cursor())?;
    let ty = ty(parser)?;
    let default = if parser.cursor().eat_symbol(Symbol::Assign) {
        Some(expression(parser)?)
    } else {
        None
    };

    Ok(StructField {
        attributes,
        visibility,
        write_visibility,
        name,
        ty,
        default,
    })
}

/// Warns of the words from `start` up to `next`, which the field's `mut` makes needless; the fix removes them.
fn redundant_visibility(cursor: &mut FaultCursor, start: Span, next: Span) {
    let span = Span {
        end: next.start,
        ..start
    };
    let fix = Fix {
        span,
        replacement: "".into(),
        message: "remove it".into(),
        safety: FixSafety::Safe,
    };
    let warning = Fault::new_warning(FaultKind::RedundantVisibility, start).with_fix(fix);
    cursor.faults_mut().push(warning);
}

/// Whether the declaration had `invariant` clauses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Invariants {
    None,
    Some,
}

/// The optional `::{ methods }`, the end of the item, and the statements: the declaration first.
fn finish_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    start: Span,
    kind: StatementKind,
    receiver: &TypeNode,
    declaring: Option<&Owner>,
    statements: &mut Vec<StatementId>,
    invariants: Invariants,
) -> AbortResult {
    // `statements` is shared with the earlier items of the file: the declaration goes in front of its own
    // methods, which are added after this index
    let declaration_index = statements.len();
    let cursor = parser.cursor();
    // after `invariant` clauses the `::` may start the next line (GRAMMAR 10.4)
    let on_line = !cursor.endline_before() || invariants == Invariants::Some;
    if on_line && cursor.eat_symbol(Symbol::ColonColon) {
        method_block_body(parser, receiver, declaring, statements)?
    };

    finish_statement(parser.cursor())?;
    let span = match parser.cursor().prev_span() {
        Some(end) => start.combine(end),
        None => start,
    };

    let declaration = parser.alloc_statement(Spanned::new(kind, span));
    statements.insert(declaration_index, declaration);
    Ok(())
}

/// `[vis] [mod] name [<generics>] ( [this,] params ) [type] [where ..] [body]`
fn trait_method<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
) -> AbortResult<TraitMethod> {
    let attributes = Arr::from_vec(leading_attributes(parser)?);
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    let modifier = function_modifier(parser.cursor());
    let safety = function_safety(parser.cursor());
    let name = expect_ident(parser.cursor())?;
    let mut signature = signature_rest(parser, visibility, modifier, name, Some(receiver.clone()))?;
    signature.safety = safety;
    signature.attributes = attributes;

    signature.head = span_since(parser, start);
    let cursor = parser.cursor();
    let body = if cursor.at_symbol(Symbol::CurlyOpen) {
        Some(block(parser)?)
    } else if cursor.at_symbol(Symbol::Arrow) {
        Some(arrow_body(parser)?)
    } else {
        None
    };

    finish_statement(parser.cursor())?;
    signature.span = span_since(parser, start);
    Ok(TraitMethod {
        signature: Arc::new(signature),
        body,
    })
}

/// `law` followed by a name: a law item of a trait (GRAMMAR 10.5, a proposal).
fn at_law(cursor: &mut crate::FaultCursor) -> bool {
    matches!(cursor.kind(), TokenKind::Ident(name) if name.as_str() == "law")
        && matches!(cursor.nth(1).kind, TokenKind::Ident(_))
}

/// `law name(params) { body }`, at the `law`.
fn law<'source, 'sinks, P: StatementHost<'source, 'sinks>>(parser: &mut P) -> AbortResult<Law> {
    parser.cursor().bump(); // `law`
    let name = expect_ident(parser.cursor())?;
    let parameters = list(parser, Symbol::RoundOpen, Symbol::RoundClose, parameter)?;
    let body = block(parser)?;
    finish_statement(parser.cursor())?;
    Ok(Law {
        name,
        parameters: Arr::from_vec(parameters),
        body,
    })
}

/// The words of a function in front of a declaration, which takes none: each is a fault, and the declaration
/// is read without it.
pub(crate) fn modifiers(cursor: &mut FaultCursor, tag: StatementTag) {
    loop {
        let kind = match cursor.kind() {
            TokenKind::Keyword(Keyword::Mut) => FaultKind::ModifierInvalidInStatement {
                modifier: TypeModifier::Mut,
                tag,
            },
            TokenKind::Keyword(Keyword::Const) => FaultKind::ModifierInvalidInStatement {
                modifier: TypeModifier::Comptime,
                tag,
            },
            TokenKind::Keyword(Keyword::Unsafe) => FaultKind::InvalidSymbolHere("unsafe".into()),
            TokenKind::Keyword(Keyword::Async) => FaultKind::InvalidSymbolHere("async".into()),
            _ => return,
        };
        let _ = fault_here(cursor, kind);
        cursor.bump();
    }
}
