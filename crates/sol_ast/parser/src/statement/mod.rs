//! Statements (GRAMMAR section 4): terminators, blocks, declarations, assignments, `return`.
//!
//! The parser supplies the arenas through [`StatementHost`] (on top of [`ExpressionHost`], which supplies the
//! expression leaves). Items are in `function.rs` and `item.rs`.

mod pattern;
#[cfg(test)]
mod tests;

pub(crate) use pattern::{binding_pattern, declare_pattern, modifier};

use ast::{
    AssignOp, BinaryOperatorKind, BodyId, Declare, Expression, ExpressionId, ExpressionKind, FaultKind,
    Function, FunctionId, Spanned, Statement, StatementId, StatementKind, TypeModifier, Visibility,
};
use utils::collections::array::Arr;
use tokenizer::{
    Cursor,
    token::{TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::span::Span;

use crate::item::{FunctionScope, function, visibility};
use crate::{
    Abort, AbortResult, ExpressionHost, Progress, Scope, StatementStart, StructLiterals,
    assign_operator, expect_symbol, expression, fault_at, fault_here, recover_statement,
    starts_expression, statement_start,
};

type SourceCursor<'source, 'sinks> = Cursor<'source, 'sinks, ast::Fault>;

/// What the statement helpers need from the parser, on top of the expression helpers.
pub(crate) trait StatementHost<'source, 'sinks>: ExpressionHost<'source, 'sinks> {
    fn alloc_statement(&mut self, statement: Statement) -> StatementId;

    fn alloc_body(&mut self, statements: Vec<StatementId>, span: Span) -> BodyId;

    fn alloc_function(&mut self, function: Function) -> FunctionId;

    /// A copy of the expression, to look at its shape (is it a place?).
    fn expression_kind(&mut self, id: ExpressionId) -> ExpressionKind;
}

/// A statement ends at `;`, at the `}` of the enclosing block, at the end of the file, or in front of a token
/// that starts a new line (GRAMMAR 1.2).
pub(crate) fn at_statement_end(cursor: &SourceCursor) -> bool {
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
pub(crate) fn finish_statement(cursor: &mut SourceCursor) -> AbortResult<bool> {
    finish(cursor, TailSemicolon::Forbidden)
}

/// Like [`finish_statement`] for a statement that can be the last expression of a block: a `;` in front of the
/// closing `}` is valid there (`{ call(); }` is a block with value none).
pub(crate) fn finish_tail_statement(cursor: &mut SourceCursor) -> AbortResult<bool> {
    finish(cursor, TailSemicolon::Allowed)
}

/// Whether a `;` directly in front of the `}` of the block is valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TailSemicolon {
    Allowed,
    Forbidden,
}

fn finish(cursor: &mut SourceCursor, tail: TailSemicolon) -> AbortResult<bool> {
    if cursor.at_symbol(Symbol::SemiColon) {
        if !semicolon_is_valid(cursor, tail) {
            let _ = fault_here(cursor, FaultKind::MisplacedSemicolon);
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
fn semicolon_is_valid(cursor: &mut SourceCursor, tail: TailSemicolon) -> bool {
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

/// Statements up to the `}` of the block ([`Scope::Block`]) or the end of the file ([`Scope::File`]); the
/// closer is not consumed. A statement that fails is recovered from, so one fault does not hide the next
/// statement and the list always ends. A `;` without a statement in front of it is a fault.
pub(crate) fn statement_list<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    scope: Scope,
) -> Vec<StatementId> {
    let mut statements = vec![];
    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        let at_closer = scope == Scope::Block && cursor.at_symbol(Symbol::CurlyClose);
        if cursor.at_endfile() || at_closer {
            return statements;
        }

        if cursor.at_symbol(Symbol::SemiColon) {
            // `;` only separates statements on one line, or turns a tail expression into a statement
            let _ = fault_here(cursor, FaultKind::EmptyStatement);
            cursor.bump();
            progress.ensure(cursor);
            continue;
        }

        let start = cursor.position();
        match statement(parser) {
            Ok(id) => statements.push(id),
            Err(Abort) => recover_statement(parser.cursor(), scope, start),
        }

        progress.ensure(parser.cursor());
    }
}

/// One statement, decided by [`statement_start`] without backtracking.
pub(crate) fn statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    parser.nested(statement_inner)
}

fn statement_inner<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    match statement_start(parser.cursor()) {
        StatementStart::Keyword(Keyword::Return) => return_statement(parser),
        StatementStart::Keyword(Keyword::Break | Keyword::Continue) => jump_statement(parser),
        StatementStart::Keyword(Keyword::If | Keyword::For | Keyword::Match)
        | StatementStart::Expression => expression_statement(parser),
        StatementStart::Keyword(_) => Err(fault_here(
            parser.cursor(),
            FaultKind::TopLevelKeywordInBody,
        )),
        StatementStart::Declare => declare(parser, DeclareScope::Local),
        StatementStart::Function => function(parser, FunctionScope::Nested),
        StatementStart::Method | StatementStart::MethodBlock | StatementStart::Cast => {
            Err(fault_here(parser.cursor(), FaultKind::MethodNotAtTopLevel))
        }
    }
}

/// Where a declaration sits: a local variable, or a global at the top level of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeclareScope {
    /// Visibility is not allowed.
    Local,
    /// Must be `const` (GRAMMAR 2.5); visibility is allowed.
    Global,
}

/// `[vis] [mod] pattern [type] ':=' expression`
pub(crate) fn declare<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    scope: DeclareScope,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    let has_visibility = parser.cursor().at(&TokenKind::Keyword(Keyword::Pub));
    let visibility = visibility(parser.cursor())?;
    if has_visibility && scope == DeclareScope::Local {
        // a fault, but the rest still parses (GRAMMAR 4.5)
        let _ = fault_here(
            parser.cursor(),
            FaultKind::VisibilityNotAllowed("a local variable".into()),
        );
    }

    let modifier_span = parser.cursor().span();
    let pattern = declare_pattern(parser)?;
    if scope == DeclareScope::Global && pattern.modifier != TypeModifier::Comptime {
        let kind = match pattern.modifier {
            TypeModifier::Mut => FaultKind::GlobalMutable,
            _ => FaultKind::GlobalNotConst,
        };
        return Err(fault_at(parser.cursor(), kind, modifier_span));
    }

    expect_symbol(parser.cursor(), Symbol::Declare)?;
    let right = expression(parser)?;
    finish_statement(parser.cursor())?;

    let span = start.combine(parser.span_of(right));
    let declare = Declare {
        attributes: Arr::new(),
        is_public: visibility != Visibility::Private,
        right,
        pattern,
        visibility,
    };
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Declare(declare), span)))
}

/// `expression`, or `place assign_operator expression` (GRAMMAR 4.2, 4.4).
///
/// A compound assignment `a += b` is stored as `a = a + b` with `a` shared by both sides, like the tree
/// printer expects.
fn expression_statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let left = expression(parser)?;
    let Some(operator) = assign_operator(parser.cursor().kind()) else {
        let ends_semicolon = finish_tail_statement(parser.cursor())?;
        let span = parser.span_of(left);
        return Ok(parser.alloc_statement(Spanned::new(
            StatementKind::Expression {
                value: left,
                ends_semicolon,
            },
            span,
        )));
    };

    assignment(parser, left, operator)
}

/// At the assign `operator` after the place `left`: `left op right`.
fn assignment<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    left: ExpressionId,
    operator: ast::AssignType,
) -> AbortResult<StatementId> {
    let operator_span = parser.cursor().span();
    if operator == ast::AssignType::Declaration {
        let kind = FaultKind::DeclareTargetNotPattern;
        return Err(fault_at(parser.cursor(), kind, operator_span));
    }

    if !is_place(&parser.expression_kind(left)) {
        let span = parser.span_of(left);
        let kind = FaultKind::InvalidAssignTarget;
        return Err(fault_at(parser.cursor(), kind, span));
    }

    parser.cursor().bump(); // the assign operator
    let mut right = expression(parser)?;
    if operator != ast::AssignType::Assign {
        let name = operator.as_str().trim_end_matches('=');
        let Some(kind) = name.parse::<BinaryOperatorKind>().ok() else {
            let kind = FaultKind::Unsupported(format!("`{}`", operator.as_str()).into());
            return Err(fault_at(parser.cursor(), kind, operator_span));
        };

        let span = parser.span_of(left).combine(parser.span_of(right));
        right = parser.alloc_expression(Expression::new(
            ExpressionKind::Binary {
                left,
                operator: Spanned::new(kind, operator_span),
                right,
            },
            span,
        ));
    }

    finish_statement(parser.cursor())?;
    let span = parser.span_of(left).combine(parser.span_of(right));
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Assign {
                left,
                op: AssignOp::Assign,
                right,
            }, span)))
}

/// A variable, a field, an index or a dereference can be assigned to.
fn is_place(kind: &ExpressionKind) -> bool {
    matches!(
        kind,
        ExpressionKind::Binding(ast::VariablePattern::Variable(_))
            | ExpressionKind::Field { .. }
            | ExpressionKind::Index { .. }
            | ExpressionKind::Deref(_)
    )
}

/// `return [expression]`
fn return_statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let keyword = parser.cursor().bump().span;
    let cursor = parser.cursor();
    let has_value = !at_statement_end(cursor) && starts_expression(cursor.kind());
    let value = if has_value {
        Some(expression(parser)?)
    } else {
        None
    };

    finish_tail_statement(parser.cursor())?;
    let span = match value {
        Some(value) => keyword.combine(parser.span_of(value)),
        None => keyword,
    };
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Return { value }, span)))
}

/// `break` and `continue`. They have no value yet.
fn jump_statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let token = parser.cursor().bump();
    let kind = match token.kind {
        TokenKind::Keyword(Keyword::Break) => ExpressionKind::Break {
            label: None,
            value: None,
        },
        _ => ExpressionKind::Continue { label: None },
    };

    let cursor = parser.cursor();
    if !at_statement_end(cursor) && starts_expression(cursor.kind()) {
        return Err(fault_here(cursor, FaultKind::JumpWithValue));
    }

    let ends_semicolon = finish_tail_statement(parser.cursor())?;
    let value = parser.alloc_expression(Spanned::new(kind, token.span));
    Ok(parser.alloc_statement(Spanned::new(
        StatementKind::Expression {
            value,
            ends_semicolon,
        },
        token.span,
    )))
}

/// `{ statements }`. The last expression statement without a `;` is the value of the block.
pub(crate) fn block<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<BodyId> {
    parser.nested(|parser| {
        let open = expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;
        let statements = parser.with_struct_literals(StructLiterals::Allowed, |parser| {
            statement_list(parser, Scope::Block)
        });
        let close = expect_symbol(parser.cursor(), Symbol::CurlyClose)?;
        Ok(parser.alloc_body(statements, open.span.combine(close.span)))
    })
}

/// `=> expression`: a body that is one tail expression.
pub(crate) fn arrow_body<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<BodyId> {
    let arrow = expect_symbol(parser.cursor(), Symbol::Arrow)?;
    let value = expression(parser)?;
    let span = arrow.span.combine(parser.span_of(value));
    let statement = parser.alloc_statement(Spanned::new(
        StatementKind::Expression {
            value,
            ends_semicolon: false,
        },
        span,
    ));
    Ok(parser.alloc_body(vec![statement], span))
}
