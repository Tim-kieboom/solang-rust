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
    BodyId, Declare, ExpressionId, FaultKind, Spanned, StatementId, StatementKind, TypeModifier,
    Visibility,
};
use tokenizer::token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol};
use utils::collections::array::Arr;

use crate::item::{FunctionScope, function, leading_attributes, visibility};
use crate::{
    Abort, AbortResult, Progress, Scope, StatementStart, StructLiterals, assign_operator,
    expect_symbol, expression, fault_at, fault_here, jump_expression, recover_statement,
    starts_expression, statement_start,
};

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

    let written = leading_attributes(parser)?;
    let id = parser.nested(parse)?;
    if !written.is_empty() && !parser.add_attributes(id, written.clone()) {
        report_unplaced(parser, &written);
    }

    Ok(id)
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

/// `{ statements }` or `{ name => statements }`, the block of a variant chain (GRAMMAR 5.8). Returns the
/// explicit payload name, when there is one, and the body.
pub(crate) fn variant_block<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<(Option<Ident>, BodyId)> {
    parser.nested(|parser| {
        let open = expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;
        let cursor = parser.cursor();
        let binding = match cursor.kind().clone() {
            TokenKind::Ident(name) if cursor.nth(1).kind == TokenKind::Symbol(Symbol::Arrow) => {
                cursor.bump();
                cursor.bump();
                Some(name)
            }
            _ => None,
        };

        let statements = parser.with_struct_literals(StructLiterals::Allowed, |parser| {
            statement_list(parser, Scope::Block)
        });
        let close = expect_symbol(parser.cursor(), Symbol::CurlyClose)?;
        let body = parser.alloc_body(statements, open.span.combine(close.span));
        Ok((binding, body))
    })
}

/// `{ body }` or `{ params => body }`, the block of a closure (GRAMMAR 5.10), at the `{`. The parameters
/// are `None` for the implicit `it`, and empty for `{=> body}`.
pub(crate) fn closure_block<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<crate::ClosureParts> {
    parser.nested(|parser| {
        let open = expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;
        let (weak, params) = if closure_params_follow(parser.cursor()) {
            let weak = weak_captures(parser)?;
            (weak, Some(closure_params(parser)?))
        } else {
            (vec![], None)
        };

        if parser.cursor().at_symbol(Symbol::CurlyClose) {
            return Err(fault_here(parser.cursor(), FaultKind::EmptyClosure));
        }

        let statements = parser.with_struct_literals(StructLiterals::Allowed, |parser| {
            statement_list(parser, Scope::Block)
        });
        let close = expect_symbol(parser.cursor(), Symbol::CurlyClose)?;
        let body = parser.alloc_body(statements, open.span.combine(close.span));
        Ok(crate::ClosureParts { weak, params, body })
    })
}

/// `weak a, weak b,` in front of the parameters of a closure (GOL.md 4). Gol only: in a sol file `weak` is a
/// parameter name like any other, so a use there is a fault but the rest still parses.
fn weak_captures<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<tokenizer::token::Ident>> {
    let mut weak = vec![];
    while at_weak_capture(parser.cursor()) {
        let word = parser.cursor().bump();
        if parser.language() != ast::Language::Gol {
            let kind = FaultKind::GolOnly("weak".into());
            let _ = crate::fault_at(parser.cursor(), kind, word.span);
        }

        weak.push(crate::expect_ident(parser.cursor())?);
        if !parser.cursor().eat_symbol(Symbol::Comma) {
            break;
        }
    }

    Ok(weak)
}

/// `weak name` followed by `,` or `=>`.
fn at_weak_capture(cursor: &mut crate::FaultCursor) -> bool {
    let at_weak = matches!(cursor.kind(), TokenKind::Ident(word) if word.as_str() == "weak");
    at_weak
        && matches!(cursor.nth(1).kind, TokenKind::Ident(_))
        && matches!(
            cursor.nth(2).kind,
            TokenKind::Symbol(Symbol::Comma | Symbol::Arrow)
        )
}

/// Whether the closure has a parameter list: a `=>` at the top level of the braces that comes before the
/// body starts. A `=>` inside a nested bracket belongs to a `match` or another closure. The cursor is after
/// the `{`.
///
/// The parameters are one list: it never crosses a line unless a `,` ends the line, and it never contains a
/// declaration. So `Fn{ sq(x int) int => x * x` is a function declared in the body (the first token starts a
/// function with a lowercase name), and a `=>` on a later line is not the parameter list.
fn closure_params_follow(cursor: &mut crate::FaultCursor) -> bool {
    let declares_function = statement_start(cursor) == StatementStart::Function
        && !matches!(cursor.kind(), TokenKind::Ident(name) if name.starts_with_capital());
    if declares_function {
        return false;
    }

    let mut depth = 0usize;
    let mut after_comma = true;
    for index in 0.. {
        let token = cursor.nth(index);
        if depth == 0 && token.nl_before && !after_comma {
            return false;
        }

        after_comma = false;
        match &token.kind {
            TokenKind::EndFile => return false,
            TokenKind::Symbol(Symbol::Arrow) if depth == 0 => return true,
            TokenKind::Symbol(Symbol::Declare | Symbol::SemiColon) if depth == 0 => return false,
            TokenKind::Symbol(Symbol::Comma) if depth == 0 => after_comma = true,
            TokenKind::Symbol(Symbol::RoundOpen | Symbol::SquareOpen | Symbol::CurlyOpen) => {
                depth += 1
            }
            TokenKind::Symbol(Symbol::RoundClose | Symbol::SquareClose | Symbol::CurlyClose) => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            }
            _ => (),
        }
    }

    false
}

/// `pattern [type] , ... =>`, the parameters of a closure; `=>` is consumed.
fn closure_params<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<ast::DeclarePattern>> {
    let mut params = vec![];
    while !parser.cursor().at_symbol(Symbol::Arrow) {
        params.push(declare_pattern(parser)?);
        if !parser.cursor().eat_symbol(Symbol::Comma) {
            break;
        }

        if parser.cursor().at_symbol(Symbol::Arrow) {
            return Err(fault_here(parser.cursor(), FaultKind::DanglingClosureComma));
        }
    }

    expect_symbol(parser.cursor(), Symbol::Arrow)?;
    Ok(params)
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
fn expression_statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let internal_type = match parser.cursor().kind() {
        TokenKind::InternalType(val) => Some(*val),
        _ => None,
    };
    let left = expression(parser)?;

    if matches!(parser.cursor().kind(), TokenKind::Symbol(Symbol::Declare)) {
        let span = parser.cursor().span();
        let kind = if let Some(ty) = internal_type {
            FaultKind::ReservedTypeName(ty.as_str().into())
        } else {
            FaultKind::DeclareTargetNotPattern
        };

        return Err(fault_at(parser.cursor(), kind, span));
    }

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
    operator: ast::AssignOperator,
) -> AbortResult<StatementId> {
    if !is_place(&parser.expression_kind(left)) {
        let span = parser.span_of(left);
        let kind = FaultKind::InvalidAssignTarget;
        return Err(fault_at(parser.cursor(), kind, span));
    }

    parser.cursor().bump(); // the assign operator
    let right = expression(parser)?;

    finish_statement(parser.cursor())?;
    let span = parser.span_of(left).combine(parser.span_of(right));
    Ok(parser.alloc_statement(Spanned::new(
        StatementKind::Assign {
            left,
            operator,
            right,
        },
        span,
    )))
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

/// `break` and `continue`.
fn jump_statement<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let value = jump_expression(parser)?;

    let ends_semicolon = finish_tail_statement(parser.cursor())?;
    let span = value.span;
    let value = parser.alloc_expression(value);
    Ok(parser.alloc_statement(Spanned::new(
        StatementKind::Expression {
            value,
            ends_semicolon,
        },
        span,
    )))
}
