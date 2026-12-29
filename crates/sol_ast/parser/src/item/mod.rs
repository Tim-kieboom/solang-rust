//! Items at the top level of a file (GRAMMAR 2): the dispatch, the item list, and what is not supported yet.

mod declaration;
mod foreign;
mod function;
mod function_helpers;
mod implementation;
mod import;

#[cfg(test)]
mod tests;

pub(crate) use declaration::{
    enum_declaration, struct_declaration, trait_declaration, type_declaration,
};
pub(crate) use function::{
    FunctionScope, cast_definition, function, function_modifier, generic_block,
    generics_definition, method, method_block, method_block_body, visibility,
    visibility_restriction,
};
pub(crate) use import::import;

use foreign::extern_block;

use crate::support::recover_statement;
use ast::{Attribute, Import, StatementId};
use tokenizer::token::DocKind;
use tokenizer::token::keyword::Keyword;
use tokenizer::token::symbol::Symbol;
use utils::{collections::array::Arr, span::Span};

use crate::statement::{DeclareScope, declare};
use crate::{
    Abort, AbortResult, FaultCursor, FaultKind, Progress, Scope, StatementHost, StatementStart,
    at_inner_attribute, attribute, attributes, fault_at, fault_here, report_unplaced,
    statement_start,
};

#[inline]
pub(crate) fn item_start<'source, 'sinks>(
    cursor: &mut FaultCursor<'source, 'sinks>,
) -> StatementStart {
    statement_start(cursor)
}

/// What an item adds to the file: statements (functions, globals), or imports (which are not statements).
#[derive(Debug, Clone, Default)]
pub(crate) struct Items {
    pub(crate) imports: Vec<Import>,
    pub(crate) attributes: Vec<Attribute>,
    pub(crate) statements: Vec<StatementId>,
}

/// One item, with the `///` docs and `#[..]` attributes in front of it on its node. A method block gives
/// several statements (they go to the first), an `import` gives one import per path (it takes none).
pub(crate) fn item<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    items: &mut Items,
) -> AbortResult {
    let written = leading_attributes(parser)?;

    let before = items.statements.len();
    let imports_before = items.imports.len();
    item_without_docs(parser, items)?;
    if let Some(first) = items.statements.get(before) {
        if !parser.add_attributes(*first, written.clone()) {
            report_unplaced(parser, &written);
        }
    } else if items.imports.len() == imports_before {
        report_unplaced(parser, &written);
    } else {
        // an `import` is not a statement: each import it makes carries the attributes
        for import in &mut items.imports[imports_before..] {
            import.attributes = Arr::from_vec(written.clone());
        }
    }

    Ok(())
}

/// Items up to the end of the file. An item that fails is recovered from (the next line starts the next
/// item), so one fault does not hide the next item and the list always ends.
///
/// `//!` docs at the very start are the attributes of the file; every `///` doc belongs to the item after
/// it (see [`item`]). What is left once the items are done has nothing to belong to.
pub(crate) fn item_list<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> Items {
    let mut items = Items::default();
    // the start of the file: `//!` docs and `#![..]` attributes, in any order
    loop {
        if let Some(doc) = parser.cursor().pop_doc_inner_only() {
            items
                .attributes
                .push(Attribute::doc(doc.text, doc.kind, doc.span));
            continue;
        }

        if at_inner_attribute(parser.cursor()) {
            match attribute(parser.cursor()) {
                Ok(attribute) => items.attributes.push(attribute),
                Err(Abort) => break,
            }
            continue;
        }

        break;
    }

    let mut progress = Progress::new(parser.cursor());
    while !parser.cursor().at_endfile() {
        let start = parser.cursor().position();
        match item(parser, &mut items) {
            Ok(()) => (),
            // every line start at the top level begins an item
            Err(Abort) => recover_statement(parser.cursor(), Scope::File, start),
        }

        progress.ensure(parser.cursor());
    }

    let position = parser.cursor().docs_position();
    while let Some(doc) = parser.cursor().pop_doc_at(&position) {
        let kind = match doc.kind {
            DocKind::Node => FaultKind::MisplacedDoc,
            DocKind::Inner => FaultKind::MisplacedInnerAttribute,
        };
        _ = fault_at(parser.cursor(), kind, doc.span);
    }

    items
}

/// The docs and attributes in front of an item, statement, field or variant, in source order: the `///`
/// docs, then the written `#[..]` attributes, then the docs after those. A `#![..]` is only allowed at the
/// start of the file, so here it is a fault and is dropped. `Err` for a malformed attribute.
pub(crate) fn leading_attributes<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<Attribute>> {
    let written = all_attributes(parser)?;
    for attribute in written.iter().filter(|it| &*it.name == "extern") {
        let kind = FaultKind::MisplacedExternAttribute;
        _ = fault_at(parser.cursor(), kind, attribute.span);
    }
    Ok(written)
}

/// [`leading_attributes`] where `#[extern(..)]` may stand: in an `extern` block.
fn all_attributes<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<Attribute>> {
    let mut written = Vec::new();
    code_docs(parser, &mut written);
    for attribute in attributes(parser.cursor())? {
        match attribute.kind {
            DocKind::Node => written.push(attribute),
            DocKind::Inner => {
                let kind = FaultKind::MisplacedInnerAttribute;
                _ = fault_at(parser.cursor(), kind, attribute.span);
            }
        }
    }

    code_docs(parser, &mut written);
    Ok(written)
}

/// Takes the docs in front of the current token. The `///` lines join into one `#[doc]` (separated by a line
/// break); a `//!` is only allowed at the start of the file, so here it is a fault and is dropped.
pub(crate) fn code_docs<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    attributes: &mut Vec<Attribute>,
) {
    let docs = parser.cursor().take_docs();
    let len = docs.iter().map(|doc| doc.text.len() + 1).sum::<usize>();
    let mut lines = String::with_capacity(len);
    let mut span: Option<Span> = None;

    for doc in docs {
        if doc.is_inner() {
            _ = fault_at(
                parser.cursor(),
                FaultKind::MisplacedInnerAttribute,
                doc.span,
            );
            continue;
        }

        if span.is_some() {
            lines.push('\n');
        }

        lines.push_str(&doc.text);
        span = Some(match span {
            Some(first) => Span {
                end: doc.span.end,
                ..first
            },
            None => doc.span,
        });
    }

    let Some(span) = span else {
        return;
    };

    let text = parser.cursor().factory_mut().get_shared_str(&lines);
    attributes.push(Attribute::doc(text, DocKind::Node, span));
}

fn item_without_docs<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    items: &mut Items,
) -> AbortResult {
    if parser.cursor().at_symbol(Symbol::Lesser) {
        return generic_block(parser, &mut items.statements);
    }

    let statement = match item_start(parser.cursor()) {
        StatementStart::MethodBlock => {
            method_block(parser, &mut items.statements)?;
            return Ok(());
        }
        StatementStart::Keyword(Keyword::Enum) => {
            enum_declaration(parser, &mut items.statements)?;
            return Ok(());
        }
        StatementStart::Keyword(Keyword::Trait) => {
            trait_declaration(parser, &mut items.statements)?;
            return Ok(());
        }
        StatementStart::Keyword(Keyword::Type) => {
            type_declaration(parser, &mut items.statements)?;
            return Ok(());
        }
        StatementStart::Keyword(Keyword::Struct) => {
            struct_declaration(parser, &mut items.statements)?;
            return Ok(());
        }
        StatementStart::Keyword(Keyword::Import) => {
            import(parser, &mut items.imports)?;
            return Ok(());
        }
        StatementStart::Keyword(Keyword::Extern) => extern_block(parser)?,
        StatementStart::Keyword(_) | StatementStart::Expression => {
            return Err(fault_here(parser.cursor(), FaultKind::ExpectedItem));
        }

        StatementStart::Method => method(parser)?,
        StatementStart::Cast => cast_definition(parser)?,
        StatementStart::Declare => declare(parser, DeclareScope::Global)?,
        StatementStart::Function => function(parser, FunctionScope::File)?,
    };

    items.statements.push(statement);
    Ok(())
}
