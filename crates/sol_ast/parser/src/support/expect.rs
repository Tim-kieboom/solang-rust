//! Small "this token must be here" helpers shared by the productions. Each records one fault and returns
//! `Abort` on failure (the rule of `docs/PARSER_DESIGN.md`, section 6).

use ast::{Fault, FaultKind};
use tokenizer::{
    Cursor,
    token::{Ident, Token, TokenKind, symbol::Symbol},
};

use crate::{Abort, AbortResult, Report};

type Cur<'src, 'a> = Cursor<'src, 'a, Fault>;

/// An `Invalid` token is the lexer's way of saying it already recorded a fault for these characters; the
/// parser must not add a second, less helpful one ("expected an expression but found Invalid(0)").
fn at_invalid(cursor: &mut Cur) -> bool {
    matches!(cursor.kind(), TokenKind::Invalid(_))
}

/// Records "expected `what` but found `<current token>`" and returns the `Abort`.
pub fn expected(cursor: &mut Cur, what: &str) -> Abort {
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
pub fn expected_one_of(cursor: &mut Cur, close: &str) -> Abort {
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
pub fn fault_here(cursor: &mut Cur, kind: FaultKind) -> Abort {
    let span = cursor.span();
    cursor.faults_mut().error(kind, span)
}

/// Consumes `symbol`, or records a fault and returns `Abort` (nothing consumed).
pub fn expect_symbol(cursor: &mut Cur, symbol: Symbol) -> AbortResult<Token> {
    if cursor.at_symbol(symbol) {
        return Ok(cursor.bump());
    }

    Err(expected(cursor, symbol.as_str()))
}

/// Consumes an identifier, or records a fault and returns `Abort` (nothing consumed).
pub fn expect_ident(cursor: &mut Cur) -> AbortResult<Ident> {
    if let TokenKind::Ident(_) = cursor.kind() {
        if let TokenKind::Ident(ident) = cursor.bump().kind {
            return Ok(ident);
        }
    }

    if at_invalid(cursor) {
        return Err(Abort);
    }

    let kind = FaultKind::ExpectedIdent(cursor.kind().clone());
    let span = cursor.span();
    Err(cursor.faults_mut().error(kind, span))
}

#[cfg(test)]
mod tests {
    use super::*;
    use utils::{collections::shared_str::SharedStrFactory, span::FileId};

    fn with<R>(src: &str, f: impl FnOnce(&mut Cur) -> R) -> (R, usize) {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<Fault> = vec![];
        let result = {
            let mut cursor = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
            f(&mut cursor)
        };
        (result, faults.len())
    }

    #[test]
    fn expect_symbol_consumes_on_match() {
        let (ok, faults) = with("( a", |c| {
            let ok = expect_symbol(c, Symbol::RoundOpen).is_ok();
            ok && matches!(c.kind(), TokenKind::Ident(_))
        });
        assert!(ok);
        assert_eq!(faults, 0);
    }

    #[test]
    fn expect_symbol_records_one_fault_and_consumes_nothing() {
        let (result, faults) = with("a )", |c| {
            let result = expect_symbol(c, Symbol::RoundClose);
            (result.is_err(), matches!(c.kind(), TokenKind::Ident(_)))
        });
        assert_eq!(result, (true, true));
        assert_eq!(faults, 1);
    }

    #[test]
    fn expect_ident_returns_the_ident() {
        let (name, faults) = with("name :=", |c| {
            expect_ident(c)
                .map(|i| i.str.to_string())
                .unwrap_or_default()
        });
        assert_eq!(name, "name");
        assert_eq!(faults, 0);
    }

    #[test]
    fn expect_ident_fails_on_anything_else_without_consuming() {
        let (result, faults) = with("1 a", |c| {
            (
                expect_ident(c).is_err(),
                matches!(c.kind(), TokenKind::Literal(_)),
            )
        });
        assert_eq!(result, (true, true));
        assert_eq!(faults, 1);
    }
}
