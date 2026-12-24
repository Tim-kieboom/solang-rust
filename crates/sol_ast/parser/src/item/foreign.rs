//! `extern "C" ( .. )` (GRAMMAR 5.21): signatures of functions that are not written in sol.

use std::sync::Arc;

use ast::{
    Attribute, AttributeTokenKind, ExternBlock, ExternFunction, Foreign, Safety, Spanned,
    StatementId, StatementKind,
};
use tokenizer::token::{Literal, StringKind, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{collections::array::Arr, collections::shared_str::SharedStr, span::Span};

use super::{all_attributes, function::signature_rest, visibility};
use crate::{
    Abort, AbortResult, FaultKind, Progress, StatementHost, expect_ident, expect_symbol, expected,
    fault_at, fault_here, function_modifier,
};

const ABI: &str = "C";

/// The block, at the `extern` keyword. A function that fails is skipped (its fault is recorded) and the
/// others are kept.
pub(super) fn extern_block<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    if !parser.cursor().eat(&TokenKind::Keyword(Keyword::Extern)) {
        return Err(expected(parser.cursor(), "`extern`"));
    }
    abi(parser)?;
    expect_symbol(parser.cursor(), Symbol::RoundOpen)?;

    let mut functions = Vec::new();
    let mut progress = Progress::new(parser.cursor());
    let end = loop {
        let cursor = parser.cursor();
        if cursor.at_symbol(Symbol::RoundClose) || cursor.at_endfile() {
            break expect_symbol(cursor, Symbol::RoundClose)?.span;
        }

        let position = cursor.position();
        match extern_function(parser) {
            Ok(function) => functions.push(function),
            Err(Abort) => skip_to_next_function(parser, position),
        }

        progress.ensure(parser.cursor());
    };

    let block = ExternBlock {
        attributes: Arr::new(),
        functions: Arr::from_vec(functions),
    };
    let span = Span {
        end: end.end,
        ..start
    };
    Ok(parser.alloc_statement(Spanned::new(StatementKind::ExternBlock(block), span)))
}

fn abi<'source, 'sinks, P: StatementHost<'source, 'sinks>>(parser: &mut P) -> AbortResult {
    let cursor = parser.cursor();
    let TokenKind::Literal(Literal::String(abi)) = cursor.kind() else {
        return Err(expected(cursor, "the name of an ABI"));
    };
    let unknown = (abi.kind != StringKind::Plain || &*abi.str != ABI).then(|| abi.str.to_string());
    if let Some(unknown) = unknown {
        // the block still parses
        let _ = fault_here(cursor, FaultKind::UnknownAbi(unknown.into()));
    }
    cursor.bump();
    Ok(())
}

/// `[attribute*] [vis] ['unsafe'] IDENT '(' params ')' [type]`
fn extern_function<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<ExternFunction> {
    let attributes = all_attributes(parser)?;
    let visibility = visibility(parser.cursor())?;
    let safety = if parser.cursor().eat(&TokenKind::Keyword(Keyword::Unsafe)) {
        Safety::Unsafe
    } else {
        Safety::Safe
    };
    let modifier = function_modifier(parser.cursor());
    let name = expect_ident(parser.cursor())?;
    if parser.cursor().at_symbol(Symbol::Lesser) {
        return Err(expected(parser.cursor(), Symbol::RoundOpen.as_str()));
    }

    let start = name.span;
    let mut signature = signature_rest(parser, visibility, modifier, name, None)?;
    if !signature.generics.is_empty() {
        return Err(fault_at(
            parser.cursor(),
            FaultKind::ExpectedExactToken {
                expected: "a signature without `where`".into(),
                found: "`where`".into(),
            },
            start,
        ));
    }
    let cursor = parser.cursor();
    if cursor.at_symbol(Symbol::CurlyOpen) || cursor.at_symbol(Symbol::Arrow) {
        return Err(fault_here(cursor, FaultKind::BodyInExternBlock));
    }
    if !(cursor.at_symbol(Symbol::RoundClose) || cursor.endline_before()) {
        return Err(expected(cursor, "a newline or `)`"));
    }

    let symbol = match attributes.iter().find(|it| &*it.name == "extern") {
        Some(attribute) => symbol(parser, attribute)?,
        None => signature.name.str.clone(),
    };
    signature.attributes = Arr::from_vec(attributes);
    Ok(ExternFunction {
        foreign: Foreign { symbol, safety },
        signature: Arc::new(signature),
    })
}

/// The `sym` of `#[extern(name("sym"))]`.
fn symbol<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    attribute: &Attribute,
) -> AbortResult<SharedStr> {
    let arguments = attribute.arguments.as_deref().unwrap_or_default();
    if let [name, open, symbol, close] = arguments
        && &*name.text == "name"
        && &*open.text == "("
        && &*close.text == ")"
        && let AttributeTokenKind::Literal(Literal::String(symbol)) = &symbol.kind
        && symbol.kind == StringKind::Plain
    {
        return Ok(symbol.str.clone());
    }
    Err(fault_at(
        parser.cursor(),
        FaultKind::ExpectedExactToken {
            expected: "`name(\"symbol\")`".into(),
            found: "something else".into(),
        },
        attribute.span,
    ))
}

/// After a broken function: skips to the `)` of the block or to the next line, over whole brackets. Always
/// consumes a token when the broken function consumed nothing, so the loop cannot stall.
fn skip_to_next_function<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    start: usize,
) {
    let cursor = parser.cursor();
    let mut depth = 0usize;
    let mut moved = cursor.position() != start;
    while !cursor.at_endfile() {
        let outside = depth == 0;
        if outside && (cursor.at_symbol(Symbol::RoundClose) || (moved && cursor.endline_before())) {
            return;
        }
        if [Symbol::RoundOpen, Symbol::CurlyOpen, Symbol::SquareOpen]
            .iter()
            .any(|open| cursor.at_symbol(*open))
        {
            depth += 1;
        } else if [Symbol::RoundClose, Symbol::CurlyClose, Symbol::SquareClose]
            .iter()
            .any(|close| cursor.at_symbol(*close))
        {
            depth = depth.saturating_sub(1);
        }
        cursor.bump();
        moved = true;
    }
}
