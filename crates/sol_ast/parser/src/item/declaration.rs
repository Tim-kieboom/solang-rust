//! `struct`, `union` and `enum` (GRAMMAR 2.6 - 2.8), with their optional method block (`)::{ ... }`).
//!
//! Each parser returns the declaration statement followed by the methods of its block.

use ast::{
    EnumDeclaration, EnumVariant, FaultKind, GenericType, GenericTypeKind, Spanned, StatementId,
    StatementKind, StructDeclaration, StructField, TraitDeclaration, TraitMethod, TupleField,
    TypeNode, UnionDeclaration, UnionVariant, VariantKind, Visibility,
};
use std::sync::Arc;

use tokenizer::token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{collections::array::Arr, span::Span};

use crate::{
    Abort, AbortResult, Progress, Scope, StatementHost, expect_ident, expect_symbol, expression,
    fault_here, finish_statement, function_modifier, generics_definition,
    item::function::{signature_rest, span_since},
    leading_attributes, list, method_block_body, recover_item,
    statement::{arrow_body, block},
    ty, visibility, visibility_restriction,
};

/// `[vis] struct Name [<generics>] ( fields ) [:: { methods }]`, at `pub` or `struct`.
pub(crate) fn struct_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    parser.cursor().bump(); // `struct`
    let name = expect_ident(parser.cursor())?;
    let generics = generics_definition(parser)?;
    let fields = list(parser, Symbol::RoundOpen, Symbol::RoundClose, struct_field)?;

    let mut receiver_arguments = Vec::new();
    for generic in &generics {
        let kind = match generic {
            ast::Generic::Lifetime(lifetime) => GenericTypeKind::Lifetime(lifetime.clone()),
            ast::Generic::Type(GenericType { name, .. }) => {
                GenericTypeKind::Type(TypeNode::Custom(name.str.clone()))
            }
        };

        receiver_arguments.push(kind);
    }

    let receiver = if generics.is_empty() {
        TypeNode::Custom(name.str.clone())
    } else {
        TypeNode::Generic {
            name: name.str.clone(),
            args: Arr::from_vec(receiver_arguments),
        }
    };

    let kind = StatementKind::Struct(StructDeclaration {
        attributes: Arr::new(),
        visibility,
        name,
        lifetimes: Arr::new(),
        generics: Arr::from_vec(generics),
        fields: Arr::from_vec(fields),
    });
    finish_declaration(parser, start, kind, &receiver, statements)
}

/// `[vis] union Name ( variants ) [:: { methods }]`, at `pub` or `union`.
pub(crate) fn union_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    parser.cursor().bump(); // `union`
    let name = expect_ident(parser.cursor())?;
    let variants = list(parser, Symbol::RoundOpen, Symbol::RoundClose, union_variant)?;

    let receiver = TypeNode::Custom(name.str.clone());
    let kind = StatementKind::Union(UnionDeclaration {
        attributes: Arr::new(),
        visibility,
        name,
        variants: Arr::from_vec(variants),
    });
    finish_declaration(parser, start, kind, &receiver, statements)
}

/// `[vis] enum Name [as type] ( Variant [= value], ... ) [:: { methods }]`, at `pub` or `enum`.
pub(crate) fn enum_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    parser.cursor().bump(); // `enum`
    let name = expect_ident(parser.cursor())?;
    let representation = if parser.cursor().eat(&TokenKind::Keyword(Keyword::As)) {
        Some(ty(parser)?)
    } else {
        None
    };

    let variants = list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
        let attributes = Arr::from_vec(leading_attributes(parser)?);
        let name = expect_ident(parser.cursor())?;
        let value = if parser.cursor().eat_symbol(Symbol::Assign) {
            Some(expression(parser)?)
        } else {
            None
        };
        Ok(EnumVariant {
            attributes,
            name,
            value,
        })
    })?;

    let receiver = TypeNode::Custom(name.str.clone());
    let kind = StatementKind::Enum(EnumDeclaration {
        attributes: Arr::new(),
        visibility,
        name,
        representation,
        variants: Arr::from_vec(variants),
    });
    finish_declaration(parser, start, kind, &receiver, statements)
}
/// `[vis] trait Name { methods }`, at `pub` or `trait`. A method is a signature, optionally with a default
/// body; each one ends at a newline or `;`. A method that fails is skipped, the others are kept.
pub(crate) fn trait_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    parser.cursor().bump(); // `trait`
    let name = expect_ident(parser.cursor())?;
    let receiver = TypeNode::Custom(name.str.clone());
    expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;

    let mut methods = vec![];
    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        if cursor.at_endfile() || cursor.at_symbol(Symbol::CurlyClose) {
            break;
        }

        let position = cursor.position();
        match trait_method(parser, &receiver) {
            Ok(method) => methods.push(method),
            Err(Abort) => recover_item(parser.cursor(), Scope::Block, position, |_| true),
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
        methods: Arr::from_vec(methods),
    };

    let trait_ = Spanned::new(StatementKind::Trait(declaration), span);
    statements.push(parser.alloc_statement(trait_));
    Ok(())
}

/// `[vis] [mut(crate) | mut(super)] name type [= default]`
fn struct_field<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StructField> {
    let attributes = Arr::from_vec(leading_attributes(parser)?);
    let visibility = visibility(parser.cursor())?;
    let write_visibility = if parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut)) {
        match visibility_restriction(parser.cursor())? {
            Some(restriction) => restriction,
            None => {
                return Err(fault_here(
                    parser.cursor(),
                    FaultKind::ExpectedWriteVisibility,
                ));
            }
        }
    } else {
        Visibility::Private
    };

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

/// `Name`, `Name(types)` or `Name{field type, ...}`
fn union_variant<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<UnionVariant> {
    let attributes = Arr::from_vec(leading_attributes(parser)?);
    let name = expect_ident(parser.cursor())?;
    let cursor = parser.cursor();
    let kind = if cursor.endline_before() {
        VariantKind::Unit
    } else if cursor.at_symbol(Symbol::RoundOpen) {
        let types = list(parser, Symbol::RoundOpen, Symbol::RoundClose, ty)?;
        VariantKind::Tuple(Arr::from_vec(types))
    } else if cursor.at_symbol(Symbol::CurlyOpen) {
        let fields = list(parser, Symbol::CurlyOpen, Symbol::CurlyClose, |parser| {
            let name: Ident = expect_ident(parser.cursor())?;
            let ty = ty(parser)?;
            Ok(TupleField { name, ty })
        })?;
        VariantKind::Named(Arr::from_vec(fields))
    } else {
        VariantKind::Unit
    };

    Ok(UnionVariant {
        attributes,
        name,
        kind,
    })
}

/// The optional `::{ methods }`, the end of the item, and the statements: the declaration first.
fn finish_declaration<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    start: Span,
    kind: StatementKind,
    receiver: &TypeNode,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    // `statements` is shared with the earlier items of the file: the declaration goes in front of its own
    // methods, which are added after this index
    let declaration_index = statements.len();
    let cursor = parser.cursor();
    if !cursor.endline_before() && cursor.eat_symbol(Symbol::ColonColon) {
        method_block_body(parser, receiver, statements)?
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
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    let modifier = function_modifier(parser.cursor());
    let name = expect_ident(parser.cursor())?;
    let mut signature = signature_rest(parser, visibility, modifier, name, Some(receiver.clone()))?;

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
