use ast::Fault;
use tokenizer::{
    Cursor,
    token::{TokenKind, symbol::Symbol},
};
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

use crate::{expect_ident, expect_symbol};
type Cur<'src, 'a> = Cursor<'src, 'a, Fault>;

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
