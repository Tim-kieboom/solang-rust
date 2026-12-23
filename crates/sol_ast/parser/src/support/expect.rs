//! Small "this token must be here" helpers shared by the productions. Each records one fault and returns
//! `Abort` on failure (the rule of `docs/PARSER_DESIGN.md`, section 6).

use crate::FaultKind;
use tokenizer::token::{Ident, Token, TokenKind, symbol::Symbol};
use utils::span::Span;

use crate::{Abort, AbortResult, FaultCursor, Report};

/// An `Invalid` token is the lexer's way of saying it already recorded a fault for these characters; the
/// parser must not add a second, less helpful one ("expected an expression but found Invalid(0)").
fn at_invalid(cursor: &mut FaultCursor) -> bool {
    matches!(cursor.kind(), TokenKind::Invalid(_))
}

/// Records "expected `what` but found `<current token>`" and returns the `Abort`.
pub(crate) fn expected(cursor: &mut FaultCursor, what: &str) -> Abort {
    if at_invalid(cursor) {
        return Abort;
    }

    let kind = FaultKind::ExpectedExactToken {
        expected: what.into(),
        found: cursor.kind().to_string().into(),
    };
    let span = cursor.span();
    cursor.faults_mut().error(kind, span)
}

/// Records "expected one of `,`, `close`".
pub(crate) fn expected_one_of(cursor: &mut FaultCursor, close: &str) -> Abort {
    if at_invalid(cursor) {
        return Abort;
    }

    let kind = FaultKind::ExpectedOneOfTokens {
        expected: format!(",`, `{close}").into(),
        found: cursor.kind().to_string().into(),
    };
    let span = cursor.span();
    cursor.faults_mut().error(kind, span)
}

/// Records `kind` as a fault at the current token and returns the `Abort`.
pub(crate) fn fault_here(cursor: &mut FaultCursor, kind: FaultKind) -> Abort {
    let span = cursor.span();
    cursor.faults_mut().error(kind, span)
}

/// Records `kind` as a fault at `span` and returns the `Abort`.
pub(crate) fn fault_at(cursor: &mut FaultCursor, kind: impl Into<FaultKind>, span: Span) -> Abort {
    cursor.faults_mut().error(kind, span)
}

/// Consumes `symbol`, or records a fault and returns `Abort` (nothing consumed).
pub(crate) fn expect_symbol(cursor: &mut FaultCursor, symbol: Symbol) -> AbortResult<Token> {
    if cursor.at_symbol(symbol) {
        return Ok(cursor.bump());
    }

    Err(expected(cursor, symbol.as_str()))
}

/// Consumes an identifier, or records a fault and returns `Abort` (nothing consumed).
pub(crate) fn expect_ident(cursor: &mut FaultCursor) -> AbortResult<Ident> {
    match cursor.kind() {
        TokenKind::InternalType(ty) => {
            let ty = *ty;
            let span = cursor.span();
            let kind = FaultKind::ReservedTypeName(ty.as_str().into());
            return Err(fault_at(cursor, kind, span));
        }
        TokenKind::Keyword(keyword) => {
            let keyword = *keyword;
            let span = cursor.span();
            let kind = FaultKind::ReservedKeyword(keyword.as_str().into());
            return Err(fault_at(cursor, kind, span));
        }
        TokenKind::Ident(_) => {
            if let TokenKind::Ident(ident) = cursor.bump().kind {
                return Ok(ident.clone());
            }
        }
        _ => (),
    }

    if at_invalid(cursor) {
        return Err(Abort);
    }

    let kind = FaultKind::ExpectedIdent(cursor.kind().to_string().into());
    let span = cursor.span();
    Err(cursor.faults_mut().error(kind, span))
}
