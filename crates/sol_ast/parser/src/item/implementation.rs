//! `impl` definitions (GRAMMAR 2.3): `impl Trait { .. }`, the compact `impl Trait method(..) => ..`, and the
//! stacked marker form `impl(A, B) {}`. They sit in a method block or right after a declaration.

use crate::support::recover_statement;
use ast::{
    AssociatedTypeImpl, Constness, GenericType, GenericTypeKind, ImplDeclaration, Spanned,
    StatementId, StatementKind, TypeModifier, TypeNode, TypeNodeKind,
};
use tokenizer::token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::collections::array::Arr;

use crate::{
    Abort, AbortResult, FaultKind, Progress, Scope, StatementHost, expect_ident, expect_symbol,
    fault_here,
    item::function::{
        at_associated_constant, constant_member, function_modifier, generics_definition,
        method_block_member, span_since, where_clause,
    },
    statement::finish_statement,
    ty,
};

/// `impl ..`, at the `impl`. `receiver` is the type of the block the impl sits in.
pub(crate) fn impl_definition<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    parser.cursor().bump_keyword(Keyword::Impl);

    let mut declaration = ImplDeclaration {
        attributes: Arr::new(),
        receiver: receiver.clone(),
        generics: Arr::new(),
        head_bounds: Arr::new(),
        constness: Constness::Runtime,
        traits: Arr::new(),
        associated_types: Arr::new(),
        members: Arr::new(),
    };

    if parser.cursor().at_symbol(Symbol::RoundOpen) {
        stacked(parser, &mut declaration)?;
    } else {
        single(parser, &mut declaration)?;
    }

    finish_statement(parser.cursor())?;
    let span = span_since(parser, start);
    let kind = StatementKind::Impl(declaration);
    Ok(parser.alloc_statement(Spanned::new(kind, span)))
}

/// `(A, B) {}`: several traits without required methods; the braces stay empty.
fn stacked<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    declaration: &mut ImplDeclaration,
) -> AbortResult {
    let traits = crate::list(parser, Symbol::RoundOpen, Symbol::RoundClose, ty)?;
    if traits.is_empty() {
        return Err(fault_here(parser.cursor(), FaultKind::EmptyStackedImpl));
    }

    declaration.traits = Arr::from_vec(traits);
    expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;
    if !parser.cursor().at_symbol(Symbol::CurlyClose) {
        return Err(fault_here(parser.cursor(), FaultKind::StackedImplBody));
    }

    parser.cursor().bump();
    Ok(())
}

/// `[<generics>] [const] Trait [where ..]`, then `{ members }` or one compact member.
fn single<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    declaration: &mut ImplDeclaration,
) -> AbortResult {
    let mut generics = generics_definition(parser)?;
    declaration.constness = if function_modifier(parser.cursor()) == TypeModifier::Comptime {
        Constness::Const
    } else {
        Constness::Runtime
    };
    declaration.traits = Arr::from_vec(vec![ty(parser)?]);
    if parser.cursor().at(&TokenKind::Keyword(Keyword::Where)) {
        // it may also bound a parameter that the head of the block declares
        let declared = generics.len();
        generics.extend(head_parameters(&declaration.receiver));
        // what lifetimes outlive is for the borrow checker, which does not read it of an impl yet
        where_clause(parser, &mut generics, None)?;
        let head = generics.split_off(declared);
        declaration.head_bounds = head
            .into_iter()
            .filter(|it| !it.bounds.is_empty() || !it.lifetime_bounds.is_empty())
            .collect::<Vec<_>>()
            .into();
    }

    declaration.generics = Arr::from_vec(generics);
    if !parser.cursor().at_symbol(Symbol::CurlyOpen) {
        // the compact form: one method, no braces
        let member = method_block_member(parser, &declaration.receiver.clone())?;
        declaration.members = Arr::from_vec(vec![member]);
        return Ok(());
    }

    parser.cursor().bump_symbol(Symbol::CurlyOpen);
    let receiver = declaration.receiver.clone();
    let mut members = vec![];
    let mut associated_types = vec![];
    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        if cursor.at_endfile() || cursor.at_symbol(Symbol::CurlyClose) {
            break;
        }

        let position = cursor.position();
        let member = if cursor.at(&TokenKind::Keyword(Keyword::Type)) {
            associated_type(parser).map(|item| associated_types.push(item))
        } else if at_associated_constant(parser.cursor()) {
            constant_member(parser).map(|item| members.push(item))
        } else {
            method_block_member(parser, &receiver).map(|item| members.push(item))
        };

        if member.is_err() {
            recover_statement(parser.cursor(), Scope::Block, position);
        }

        progress.ensure(parser.cursor());
    }

    expect_symbol(parser.cursor(), Symbol::CurlyClose)?;
    declaration.members = Arr::from_vec(members);
    declaration.associated_types = Arr::from_vec(associated_types);
    Ok(())
}

/// `type Output := int`, at the `type`.
fn associated_type<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> Result<AssociatedTypeImpl, Abort> {
    parser.cursor().bump_keyword(Keyword::Type);
    let name = expect_ident(parser.cursor())?;
    expect_symbol(parser.cursor(), Symbol::Declare)?;
    let ty = ty(parser)?;
    finish_statement(parser.cursor())?;
    Ok(AssociatedTypeImpl { name, ty })
}

/// The parameters that a head such as `Map<K, V>` declares, without bounds.
pub(crate) fn head_parameters(head: &TypeNode) -> Vec<GenericType> {
    // `Map<K, V>.Entry`: the parameters are the owner's
    if let TypeNodeKind::Member { owner, .. } = &head.kind {
        return head_parameters(owner);
    }
    let TypeNodeKind::Generic { args, .. } = &head.kind else {
        return Vec::new();
    };
    args.iter()
        .filter_map(|argument| match argument {
            GenericTypeKind::Type(TypeNode {
                kind: TypeNodeKind::Custom(name),
                ..
            }) => Some(GenericType {
                constant: None,
                name: Ident {
                    span: head.span,
                    str: name.clone(),
                },
                bounds: Arr::new(),
                lifetime_bounds: Arr::new(),
                default: None,
            }),
            _ => None,
        })
        .collect()
}
