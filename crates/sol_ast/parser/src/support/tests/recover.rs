use crate::{FaultCursor, support::recover::*};
use ast::Fault;
use tokenizer::{
    Cursor,
    token::{Token, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

fn with<R>(src: &str, f: impl FnOnce(&mut FaultCursor) -> R) -> R {
    let mut factory = SharedStrFactory::new();
    let mut faults: Vec<Fault> = vec![];
    let mut cursor = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
    f(&mut cursor)
}

/// Tokens left after recovery, as source-like text (identifiers as their text).
fn rest(c: &mut FaultCursor) -> String {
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

#[cfg(test)]
mod angle_tests {
    use super::*;
    use ast::Fault;
    use tokenizer::token::symbol::Symbol;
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

#[test]
fn a_closer_that_does_not_match_the_open_bracket_is_the_enclosing_brace() {
    // review P1: `x := ) (` leaves a `(` open; the block's `}` must not close it
    assert_eq!(
        stmt(") (\n}\nnext", Scope::Block),
        "}\nnext".replace('\n', " ")
    );
    assert_eq!(stmt("a [ b }", Scope::Block), "}");
}

#[test]
fn a_matching_closer_still_closes_the_bracket() {
    assert_eq!(stmt("f( a )\nnext", Scope::Block), "next");
    assert_eq!(stmt("a { ( b ) }\nnext", Scope::Block), "next");
}

#[test]
fn a_mismatched_closer_at_file_scope_is_skipped() {
    assert_eq!(stmt("( }\nnext", Scope::File), "next");
}

#[test]
fn list_recovery_stops_in_front_of_a_brace_that_does_not_close_its_group() {
    assert_eq!(list("a ( b } c"), "} c");
}

#[test]
fn file_scope_keeps_the_outer_bracket_when_an_inner_one_closes() {
    assert_eq!(stmt("a { ( b ) c }\nnext", Scope::File), "next");
    assert_eq!(stmt("a { ( b ) c\nnext } d\nlast", Scope::File), "last");
}
