//! Statements (GRAMMAR section 4): terminators, blocks, declarations, assignments, `return`.
//!
//! The parser supplies the arenas through [`StatementHost`] (on top of [`ExpressionHost`], which supplies the
//! expression leaves). Items are in `function.rs` and `item.rs`.

mod helpers;
mod pattern;
#[cfg(test)]
mod tests;
pub(crate) use super::statement::helpers::*;
pub(crate) use pattern::{binding_pattern, declare_pattern, modifier};

use ast::{
    AssignOp, BinaryOperatorKind, BodyId, Declare, Expression, ExpressionId, ExpressionKind,
    FaultKind, Spanned, StatementId, StatementKind, TypeModifier, Visibility,
};
use tokenizer::token::{TokenKind, keyword::Keyword, symbol::Symbol};
use utils::collections::array::Arr;

use crate::item::{FunctionScope, function, visibility};
use crate::{
    Abort, AbortResult, Progress, Scope, StatementStart, StructLiterals, assign_operator,
    expect_symbol, expression, fault_at, fault_here, recover_statement, starts_expression,
    statement_start,
};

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
            _ = fault_here(cursor, FaultKind::EmptyStatement);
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
    fn parse<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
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

    parser.nested(parse)
}

/// `[vis] [mod] pattern [type] ':=' expression`
pub(crate) fn declare<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    scope: DeclareScope,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    let has_visibility = parser.cursor().at(&PUB);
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
    Ok(parser.alloc_statement(Spanned::new(
        StatementKind::Assign {
            left,
            op: AssignOp::Assign,
            right,
        },
        span,
    )))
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
