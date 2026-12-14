//! Synchronisation after an [`Abort`](crate::Abort) (`docs/PARSER_DESIGN.md`, section 6).
//!
//! Each function skips tokens, counting bracket depth, until the parser can safely resume. They are pure
//! token skipping: no faults are recorded (the fault was recorded where it was detected).
//!
//! Progress is guaranteed by construction: the statement and item variants take the cursor position at which
//! the failed production *started*. If the production consumed something, the current token may be the first
//! of the next statement and is left alone; if it consumed nothing, the current token is skipped.

use tokenizer::{
    Cursor,
    error::TokenFault,
    token::{Token, TokenKind, symbol::Symbol},
};

/// What encloses the list being recovered, i.e. whether a stray `}` is the enclosing block's closer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Inside `{ ... }`: a `}` at depth 0 ends the recovery and is **not** consumed.
    Block,
    /// Top level of a file: there is no enclosing closer, a stray `}` is skipped like any other token.
    File,
}

/// Recovery in a statement list.
///
/// Skips until the next token is at depth 0 and either has `nl_before` (the first token of the next
/// statement; never swallowed), or the enclosing `}` ([`Scope::Block`], not consumed). A `;` at depth 0 ends
/// the broken statement and is consumed.
pub fn recover_statement<F: From<TokenFault>>(
    cursor: &mut Cursor<'_, '_, F>,
    scope: Scope,
    start: usize,
) {
    skip(cursor, scope, start, |_| true);
}

/// Recovery in an item list: like [`recover_statement`], but a line start only ends the recovery when
/// `is_item_start` accepts that token (items may continue on a following line at depth 0).
pub fn recover_item<F: From<TokenFault>>(
    cursor: &mut Cursor<'_, '_, F>,
    scope: Scope,
    start: usize,
    is_item_start: impl Fn(&Token) -> bool,
) {
    skip(cursor, scope, start, is_item_start);
}

/// Recovery in a delimited list: skips to the next `,` or closer at depth 0 and stops **in front of** it.
/// `close` is the list's own closer; it only matters for `>` (angle brackets are not counted as nesting).
///
/// Any closer (`)`, `]`, `}`) stops it, not only the list's own, so a missing closer cannot swallow the
/// rest of the file; the list helper decides what a mismatched closer means. It may consume nothing (when
/// already at `,` or a closer): the list helper consumes the `,` or ends the list, so the loop still moves on.
pub fn recover_list<F: From<TokenFault>>(cursor: &mut Cursor<'_, '_, F>, close: Symbol) {
    let mut depth = 0usize;
    while !cursor.at_endfile() {
        let kind = cursor.kind();
        let at_angle_close = close == Symbol::Greater && cursor.at_closing_angle();
        if depth == 0 && (is_symbol(kind, Symbol::Comma) || is_close(kind) || at_angle_close) {
            return;
        }

        track_depth(kind, &mut depth);
        cursor.bump();
    }
}

fn skip<F: From<TokenFault>>(
    cursor: &mut Cursor<'_, '_, F>,
    scope: Scope,
    start: usize,
    is_line_start: impl Fn(&Token) -> bool,
) {
    let mut depth = 0usize;
    while !cursor.at_endfile() {
        if depth == 0 {
            let consumed_something = cursor.position() > start;
            if scope == Scope::Block && is_symbol(cursor.kind(), Symbol::CurlyClose) {
                return;
            }

            if is_symbol(cursor.kind(), Symbol::SemiColon) {
                cursor.bump();
                return;
            }

            if consumed_something && cursor.endline_before() && is_line_start(cursor.token()) {
                return;
            }
        }

        track_depth(cursor.kind(), &mut depth);
        cursor.bump();
    }
}

fn track_depth(kind: &TokenKind, depth: &mut usize) {
    if is_open(kind) {
        *depth += 1;
    } else if is_close(kind) {
        *depth = depth.saturating_sub(1);
    }
}

fn is_symbol(kind: &TokenKind, symbol: Symbol) -> bool {
    matches!(kind, TokenKind::Symbol(s) if *s == symbol)
}

fn is_open(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Symbol(Symbol::RoundOpen | Symbol::SquareOpen | Symbol::CurlyOpen)
    )
}

fn is_close(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Symbol(Symbol::RoundClose | Symbol::SquareClose | Symbol::CurlyClose)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ast::Fault;
    use tokenizer::token::keyword::Keyword;
    use utils::{collections::shared_str::SharedStrFactory, span::FileId};

    fn with<R>(src: &str, f: impl FnOnce(&mut Cursor<Fault>) -> R) -> R {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<Fault> = vec![];
        let mut cursor = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
        f(&mut cursor)
    }

    /// Tokens left after recovery, as source-like text (identifiers as their text).
    fn rest(c: &mut Cursor<Fault>) -> String {
        let mut out = vec![];
        while !c.at_endfile() {
            out.push(c.bump().kind.to_string());
        }
        out.join(" ")
    }

    fn stmt(src: &str, scope: Scope) -> String {
        with(src, |c| {
            recover_statement(c, scope, 0);
            rest(c)
        })
    }

    #[test]
    fn stops_in_front_of_the_next_line() {
        assert_eq!(stmt("a b c\nd e", Scope::File), "d e");
    }

    #[test]
    fn the_first_token_of_the_next_statement_is_never_swallowed() {
        // the failed statement consumed `x :=`; the error is detected at `y`, which starts a new line
        with("x :=\ny := 1", |c| {
            c.bump();
            c.bump();
            recover_statement(c, Scope::File, 0);
            assert_eq!(rest(c), "y := 1");
        });
    }

    #[test]
    fn a_failed_statement_that_consumed_nothing_still_makes_progress() {
        with("a\nb c\nd", |c| {
            c.bump(); // `a`, `b` now has nl_before
            let start = c.position();
            recover_statement(c, Scope::File, start);
            assert_eq!(rest(c), "d");
        });
    }

    #[test]
    fn semicolon_ends_the_broken_statement_and_is_consumed() {
        assert_eq!(stmt("a b ; c d", Scope::File), "c d");
    }

    #[test]
    fn newlines_inside_brackets_do_not_end_recovery() {
        assert_eq!(stmt("f(a,\n b,\n c)\nnext", Scope::File), "next");
        assert_eq!(stmt("a {\n x\n y\n}\nnext", Scope::File), "next");
    }

    #[test]
    fn semicolons_inside_brackets_do_not_end_recovery() {
        assert_eq!(stmt("a { x; y } z\nnext", Scope::File), "next");
    }

    #[test]
    fn block_scope_stops_before_the_enclosing_brace() {
        assert_eq!(stmt("a b }", Scope::Block), "}");
        assert_eq!(stmt("a b } c", Scope::Block), "} c");
    }

    #[test]
    fn file_scope_skips_a_stray_brace() {
        assert_eq!(stmt("a } b\nnext", Scope::File), "next");
    }

    #[test]
    fn nested_braces_are_not_the_enclosing_brace() {
        assert_eq!(stmt("a { b } c }", Scope::Block), "}");
    }

    #[test]
    fn unbalanced_open_bracket_runs_to_the_end_without_hanging() {
        assert_eq!(stmt("f(a, b\nc\nd", Scope::File), "");
    }

    #[test]
    fn recovery_at_end_of_file_is_a_no_op() {
        assert_eq!(stmt("", Scope::File), "");
    }

    #[test]
    fn repeated_recovery_always_reaches_the_end() {
        // a statement loop that fails on every token must still terminate
        for src in [
            "} ) ] ( {",
            "a\nb\nc",
            ") ) )\n} }",
            "( ( (",
            ";;;;",
            "a ; ; b\n; c",
        ] {
            for scope in [Scope::File, Scope::Block] {
                with(src, |c| {
                    let mut steps = 0;
                    while !c.at_endfile() {
                        let start = c.position();
                        recover_statement(c, scope, start);
                        if c.position() == start {
                            // only the enclosing `}` may stop in place; the statement list ends there
                            assert_eq!(scope, Scope::Block, "{src}");
                            c.bump();
                        }
                        steps += 1;
                        assert!(steps < 100, "{src}");
                    }
                });
            }
        }
    }

    #[test]
    fn item_recovery_continues_over_lines_that_do_not_start_an_item() {
        let is_pub = |t: &Token| matches!(t.kind, TokenKind::Keyword(Keyword::Pub));
        with("a b\n c\n pub d", |c| {
            recover_item(c, Scope::File, 0, is_pub);
            assert_eq!(rest(c), "pub d");
        });
    }

    #[test]
    fn item_recovery_also_stops_at_the_enclosing_brace_and_semicolon() {
        let never = |_: &Token| false;
        with("a b }", |c| {
            recover_item(c, Scope::Block, 0, never);
            assert_eq!(rest(c), "}");
        });
        with("a ; b", |c| {
            recover_item(c, Scope::File, 0, never);
            assert_eq!(rest(c), "b");
        });
    }

    fn list(src: &str) -> String {
        with(src, |c| {
            recover_list(c, Symbol::RoundClose);
            rest(c)
        })
    }

    #[test]
    fn list_recovery_stops_in_front_of_the_comma() {
        assert_eq!(list("a b c, d)"), ", d )");
    }

    #[test]
    fn list_recovery_stops_in_front_of_a_closer() {
        assert_eq!(list("a b )"), ")");
        assert_eq!(list("a b ] c"), "] c");
        assert_eq!(list("a b } c"), "} c");
    }

    #[test]
    fn list_recovery_skips_nested_groups() {
        // commas inside the groups are skipped; the first one at depth 0 stops it
        assert_eq!(list("(x, y) [z, w] q, r"), ", r");
    }

    #[test]
    fn list_recovery_consumes_nothing_when_already_at_a_stop() {
        assert_eq!(list(", a"), ", a");
        assert_eq!(list(") a"), ") a");
    }

    #[test]
    fn list_recovery_ignores_newlines_and_semicolons() {
        assert_eq!(list("a\nb ; c\n, d"), ", d");
    }

    #[test]
    fn list_recovery_stops_at_the_end_of_the_file() {
        assert_eq!(list("a b c"), "");
    }
}

#[cfg(test)]
mod angle_tests {
    use super::*;
    use ast::Fault;
    use utils::{collections::shared_str::SharedStrFactory, span::FileId};

    fn rest(src: &str) -> String {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<Fault> = vec![];
        let mut c = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
        recover_list(&mut c, Symbol::Greater);
        let mut out = vec![];
        while !c.at_endfile() {
            out.push(c.bump().kind.to_string());
        }
        out.join(" ")
    }

    #[test]
    fn angle_list_recovery_stops_at_the_closing_angle() {
        assert_eq!(rest("1 2 > x"), "> x");
        assert_eq!(rest("1 2 >> x"), ">> x");
        assert_eq!(rest("1 2, x"), ", x");
    }

    #[test]
    fn other_lists_do_not_stop_at_an_angle() {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<Fault> = vec![];
        let mut c = Cursor::new(b"a > b )", FileId::ERROR, &mut factory, &mut faults);
        recover_list(&mut c, Symbol::RoundClose);
        assert!(c.at_symbol(Symbol::RoundClose));
    }
}
