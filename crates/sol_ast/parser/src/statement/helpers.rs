use ast::{
    Attribute, BodyId, ExpressionId, ExpressionKind, Function, FunctionId, GenericType, Statement,
    StatementId, StatementKind,
};
use std::sync::Arc;
use tokenizer::token::{TokenKind, keyword::Keyword, symbol::Symbol};
use utils::{
    collections::{array::Arr, id_arena::IdArena},
    span::Span,
};

use crate::{AbortResult, ExpressionHost, FaultCursor, FaultKind, fault_at, fault_here};

pub(super) const PUB: TokenKind = TokenKind::Keyword(Keyword::Pub);

/// What the statement helpers need from the parser, on top of the expression helpers.
pub(crate) trait StatementHost<'source, 'sinks>: ExpressionHost<'source, 'sinks> {
    fn alloc_statement(&mut self, statement: Statement) -> StatementId;

    fn alloc_body(&mut self, statements: Vec<StatementId>, span: Span) -> BodyId;

    fn alloc_function(&mut self, function: Function) -> FunctionId;

    /// A copy of the expression, to look at its shape (is it a place?).
    fn expression_kind(&mut self, id: ExpressionId) -> ExpressionKind;

    /// Puts `attributes` in front of the attributes the node of `id` already has. Returns `false`, and keeps
    /// nothing, for a statement that cannot carry attributes (an expression, an assignment, a `return`).
    fn add_attributes(&mut self, id: StatementId, attributes: Vec<Attribute>) -> bool;

    /// Gives the method or impl of `id` the bounds of the block it is in, on what the head declares.
    fn bound_head(&mut self, id: StatementId, bounds: &[GenericType]);

    /// Gives the impl of `id` the parameters written in front of its head. `false` for what is no impl.
    fn declare_generics(&mut self, id: StatementId, generics: &[GenericType]) -> bool;

    /// A copy of a statement and of a function, to look at what an item in a body was written with.
    fn statement_of(&mut self, id: StatementId) -> Statement;

    fn function_of(&mut self, id: FunctionId) -> Function;
}

/// The shared body of [`StatementHost::add_attributes`], for the hosts that own the two arenas.
pub(crate) fn add_attributes_to(
    statements: &mut IdArena<StatementId, Statement>,
    functions: &mut IdArena<FunctionId, Function>,
    id: StatementId,
    attributes: Vec<Attribute>,
) -> bool {
    fn prepend(target: &mut Arr<Attribute>, mut attributes: Vec<Attribute>) {
        attributes.extend(target.iter().cloned());
        *target = Arr::from_vec(attributes);
    }

    if attributes.is_empty() {
        return true;
    }

    match &mut statements.force_get_mut(id).kind {
        StatementKind::Declare(declare) => prepend(&mut declare.attributes, attributes),
        StatementKind::Struct(declaration) => prepend(&mut declaration.attributes, attributes),
        StatementKind::Enum(declaration) => prepend(&mut declaration.attributes, attributes),
        StatementKind::Trait(declaration) => prepend(&mut declaration.attributes, attributes),
        StatementKind::TypeAlias(declaration) => prepend(&mut declaration.attributes, attributes),
        StatementKind::Impl(declaration) => prepend(&mut declaration.attributes, attributes),
        StatementKind::ExternBlock(block) => prepend(&mut block.attributes, attributes),
        StatementKind::Function(function) => {
            let function = functions.force_get_mut(*function);
            prepend(
                &mut Arc::make_mut(&mut function.signature).attributes,
                attributes,
            );
        }
        _ => return false,
    }

    true
}

/// The shared body of [`StatementHost::bound_head`], for the hosts that own the two arenas.
pub(crate) fn bound_head_of(
    statements: &mut IdArena<StatementId, Statement>,
    functions: &mut IdArena<FunctionId, Function>,
    id: StatementId,
    bounds: &[GenericType],
) {
    match &mut statements.force_get_mut(id).kind {
        StatementKind::Impl(declaration) => {
            // the impl may bound some of them itself
            let mut all: Vec<GenericType> = declaration.head_bounds.to_vec();
            for bound in bounds {
                match all
                    .iter_mut()
                    .find(|it| it.name.as_str() == bound.name.as_str())
                {
                    Some(own) => {
                        let mut merged = own.bounds.to_vec();
                        merged.extend(bound.bounds.iter().cloned());
                        own.bounds = Arr::from_vec(merged);
                    }
                    None => all.push(bound.clone()),
                }
            }
            declaration.head_bounds = Arr::from_vec(all);
        }
        StatementKind::Function(function) => {
            let function = functions.force_get_mut(*function);
            Arc::make_mut(&mut function.signature).head_bounds = Arr::from_vec(bounds.to_vec());
        }
        _ => {}
    }
}

/// The shared body of [`StatementHost::declare_generics`], for the hosts that own the arena.
pub(crate) fn declare_generics_of(
    statements: &mut IdArena<StatementId, Statement>,
    functions: &mut IdArena<FunctionId, Function>,
    id: StatementId,
    generics: &[GenericType],
) -> bool {
    let prepend = |target: &mut Arr<GenericType>| {
        let mut all = generics.to_vec();
        all.extend(target.iter().cloned());
        *target = Arr::from_vec(all);
    };
    match &mut statements.force_get_mut(id).kind {
        StatementKind::Impl(declaration) => prepend(&mut declaration.generics),
        // a method, which keeps the names too: only some crates may write such a block
        StatementKind::Function(function) => {
            let function = functions.force_get_mut(*function);
            let signature = Arc::make_mut(&mut function.signature);
            if signature.constant || !matches!(signature.kind, ast::FunctionKind::Method { .. }) {
                return false;
            }
            prepend(&mut signature.generics);
            signature.block_generics =
                Arr::from_vec(generics.iter().map(|it| it.name.clone()).collect());
        }
        _ => return false,
    }
    true
}

/// A statement ends at `;`, at the `}` of the enclosing block, at the end of the file, or in front of a token
/// that starts a new line (GRAMMAR 1.2).
pub(crate) fn at_statement_end(cursor: &FaultCursor) -> bool {
    cursor.at_symbol(Symbol::SemiColon)
        || cursor.at_symbol(Symbol::CurlyClose)
        || cursor.at_endfile()
        || cursor.endline_before()
}

/// Ends the statement that was just parsed. Consumes a `;` (and returns `true`); a newline, `}` or the end of the
/// file also end it (`false`). Anything else is a fault: two statements on one line need a `;`.
///
/// A `;` is only valid between two statements on one line (`a(); b()`). Anything else, like a `;` at the end
/// of a line, is a [`FaultKind::MisplacedSemicolon`] (recorded; the statement is kept).
pub(crate) fn finish_statement(cursor: &mut FaultCursor) -> AbortResult<bool> {
    finish(cursor, TailSemicolon::Forbidden)
}

/// Like [`finish_statement`] for a statement that can be the last expression of a block: a `;` in front of the
/// closing `}` is valid there (`{ call(); }` is a block with value none).
pub(crate) fn finish_tail_statement(cursor: &mut FaultCursor) -> AbortResult<bool> {
    finish(cursor, TailSemicolon::Allowed)
}

/// Where a declaration sits: a local variable, or a global at the top level of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeclareScope {
    /// Visibility is not allowed.
    Local,
    /// Must be `const` (GRAMMAR 2.5); visibility is allowed.
    Global,
}

/// Whether a `;` directly in front of the `}` of the block is valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TailSemicolon {
    Allowed,
    Forbidden,
}

pub(super) fn finish(cursor: &mut FaultCursor, tail: TailSemicolon) -> AbortResult<bool> {
    if cursor.at_symbol(Symbol::SemiColon) {
        if !semicolon_is_valid(cursor, tail) {
            _ = fault_here(cursor, FaultKind::MisplacedSemicolon);
        }

        cursor.bump();
        return Ok(true);
    }

    if at_statement_end(cursor) {
        return Ok(false);
    }

    Err(fault_here(cursor, FaultKind::ExpectedStatementEnd))
}

/// At a `;`: it separates two statements on one line, or closes a block tail.
pub(super) fn semicolon_is_valid(cursor: &mut FaultCursor, tail: TailSemicolon) -> bool {
    let next = cursor.nth(1);
    let before_closer = matches!(next.kind, TokenKind::Symbol(Symbol::CurlyClose));
    if before_closer {
        return tail == TailSemicolon::Allowed;
    }

    // `;;` is reported once, as an empty statement
    let next_is_semicolon = matches!(next.kind, TokenKind::Symbol(Symbol::SemiColon));
    let starts_statement = !matches!(next.kind, TokenKind::EndFile);
    (starts_statement && !next.nl_before) || next_is_semicolon
}

/// A variable, a field, an index or a dereference can be assigned to.
pub(super) fn is_place(kind: &ExpressionKind) -> bool {
    matches!(
        kind,
        ExpressionKind::Binding(ast::VariablePattern::Variable(_))
            | ExpressionKind::Field { .. }
            | ExpressionKind::Index { .. }
            | ExpressionKind::Deref(_)
    )
}

/// Reports the first of `written` as a fault: the item or statement after it cannot carry attributes (an
/// expression, an `import`, ..), and an attribute is never dropped without a word. A doc is
/// `MisplacedDoc`, anything else `MisplacedAttribute`.
pub(crate) fn report_unplaced<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    written: &[Attribute],
) {
    let Some(first) = written.first() else {
        return;
    };

    let kind = if first.is_doc() {
        FaultKind::MisplacedDoc
    } else {
        FaultKind::MisplacedAttribute
    };
    _ = fault_at(parser.cursor(), kind, first.span);
}
