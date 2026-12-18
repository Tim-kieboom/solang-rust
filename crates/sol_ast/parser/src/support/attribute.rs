//! Attributes: `#[name]`, `#[name(arguments)]` and the inner form `#![name]` (GRAMMAR 5.11). The parser keeps
//! the name and the argument tokens; what an attribute means is for a later stage.

use ast::Attribute;
use tokenizer::token::{DocKind, Token, TokenKind, symbol::Symbol};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::Span,
};

use crate::{AbortResult, FaultCursor, expect_symbol, expected};

/// Whether the current token starts an inner attribute: `#!`.
pub(crate) fn at_inner_attribute(cursor: &mut FaultCursor) -> bool {
    cursor.at_symbol(Symbol::Hash) && matches!(cursor.nth(1).kind, TokenKind::Symbol(Symbol::Not))
}

/// The attributes written in a row (`#[a] #![b] #[c]`), up to the first token that is not a `#`. The caller
/// decides which of the two forms is allowed where.
pub(crate) fn attributes(cursor: &mut FaultCursor) -> AbortResult<Vec<Attribute>> {
    let mut all = Vec::new();
    while cursor.at_symbol(Symbol::Hash) {
        all.push(attribute(cursor)?);
    }

    Ok(all)
}

/// One attribute: `# [ name [( tokens )] ]` or `# ! [ name [( tokens )] ]`. Consumes at least the `#`.
pub(crate) fn attribute(cursor: &mut FaultCursor) -> AbortResult<Attribute> {
    let start = cursor.span();
    cursor.bump();
    let kind = if cursor.eat_symbol(Symbol::Not) {
        DocKind::Inner
    } else {
        DocKind::Node
    };

    expect_symbol(cursor, Symbol::SquareOpen)?;
    let name = attribute_name(cursor)?;
    let arguments = if cursor.at_symbol(Symbol::RoundOpen) {
        Some(attribute_arguments(cursor)?)
    } else {
        None
    };

    let close = expect_symbol(cursor, Symbol::SquareClose)?;
    Ok(Attribute {
        kind,
        name,
        arguments,
        span: Span {
            end: close.span.end,
            ..start
        },
    })
}

/// An identifier, a keyword (`if`), or `?`.
fn attribute_name(cursor: &mut FaultCursor) -> AbortResult<SharedStr> {
    let text = match cursor.kind() {
        TokenKind::Ident(ident) => ident.as_str().to_string(),
        TokenKind::Keyword(_) => cursor.kind().to_string(),
        TokenKind::Symbol(Symbol::Question) => Symbol::Question.to_string(),
        _ => return Err(expected(cursor, "an attribute name")),
    };

    cursor.bump();
    Ok(cursor.factory_mut().get_shared_str(&text))
}

/// The tokens between the parentheses, brackets inside them balanced. The `(` is the current token.
fn attribute_arguments(cursor: &mut FaultCursor) -> AbortResult<Arr<Token>> {
    let closer = cursor.matching_close().filter(|&closer| {
        matches!(
            cursor.nth(closer).kind,
            TokenKind::Symbol(Symbol::RoundClose)
        )
    });
    let Some(closer) = closer else {
        return Err(expected(cursor, "`)` to close the attribute arguments"));
    };

    cursor.bump();
    let tokens = (1..closer).map(|_| cursor.bump()).collect();
    cursor.bump();
    Ok(Arr::from_vec(tokens))
}
