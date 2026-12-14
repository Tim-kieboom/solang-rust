//! Items at the top level of a file (GRAMMAR 2): the dispatch, the item list, and what is not supported yet.

mod declaration;
mod function;
mod import;

#[cfg(test)]
mod tests;

pub(crate) use declaration::{
    enum_declaration, struct_declaration, trait_declaration, union_declaration,
};
pub(crate) use function::{
    FunctionScope, cast_definition, function, function_modifier, generics_definition, method,
    method_block, method_block_body, visibility, visibility_restriction,
};
pub(crate) use import::import;

use ast::{FaultKind, Import, StatementId};
use tokenizer::token::keyword::Keyword;

use crate::statement::{DeclareScope, declare};
use crate::{
    Abort, AbortResult, Progress, Scope, StatementHost, StatementStart, fault_here, recover_item,
    statement_start,
};
#[cfg(test)]
use tokenizer::Cursor;

/// Records "`what` is not supported yet" at the current token and returns the `Abort`. Nothing is consumed;
/// the recovery of the caller skips the construct.
#[cfg(test)]
pub(crate) fn unsupported(cursor: &mut Cursor<'_, '_, ast::Fault>, what: &str) -> Abort {
    fault_here(cursor, ast::FaultKind::Unsupported(what.into()))
}

/// What an item adds to the file: statements (functions, globals), or imports (which are not statements).
#[derive(Debug, Clone, Default)]
pub(crate) struct Items {
    pub statements: Vec<StatementId>,
    pub imports: Vec<Import>,
}

/// One item. A method block gives several statements, an `import` gives one import per path.
pub(crate) fn item<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Items> {
    let statements = |statements: Vec<StatementId>| Items {
        statements,
        imports: vec![],
    };

    match statement_start(parser.cursor()) {
        StatementStart::Function => Ok(statements(vec![function(parser, FunctionScope::File)?])),
        StatementStart::Method => Ok(statements(vec![method(parser)?])),
        StatementStart::MethodBlock => Ok(statements(method_block(parser)?)),
        StatementStart::Declare => Ok(statements(vec![declare(parser, DeclareScope::Global)?])),
        StatementStart::Keyword(Keyword::Import) => Ok(Items {
            statements: vec![],
            imports: import(parser)?,
        }),
        StatementStart::Cast => Ok(statements(vec![cast_definition(parser)?])),
        StatementStart::Keyword(Keyword::Struct) => Ok(statements(struct_declaration(parser)?)),
        StatementStart::Keyword(Keyword::Union) => Ok(statements(union_declaration(parser)?)),
        StatementStart::Keyword(Keyword::Enum) => Ok(statements(enum_declaration(parser)?)),
        StatementStart::Keyword(Keyword::Trait) => Ok(statements(trait_declaration(parser)?)),
        StatementStart::Keyword(_) | StatementStart::Expression => {
            Err(fault_here(parser.cursor(), FaultKind::ExpectedItem))
        }
    }
}

/// Items up to the end of the file. An item that fails is recovered from (the next line starts the next
/// item), so one fault does not hide the next item and the list always ends.
pub(crate) fn item_list<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> Items {
    let mut all = Items::default();
    let mut progress = Progress::new(parser.cursor());
    while !parser.cursor().at_endfile() {
        let start = parser.cursor().position();
        match item(parser) {
            Ok(items) => {
                all.statements.extend(items.statements);
                all.imports.extend(items.imports);
            }
            // every line start at the top level begins an item
            Err(Abort) => recover_item(parser.cursor(), Scope::File, start, |_| true),
        }

        progress.ensure(parser.cursor());
    }

    all
}
