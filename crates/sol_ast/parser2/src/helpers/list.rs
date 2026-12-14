//! The delimited-list helper: the comma / closer / newline rules of GRAMMAR 1.2, written once.
//!
//! Everything comma-separated (args, params, array/tuple/struct literals, union variants, generics) goes
//! through [`list`]. If this is right, every list in the language is right.

use ast::{Fault, FaultKind};
use tokenizer::{
    Cursor,
    token::{TokenKind, symbol::Symbol},
};

use crate::{
    Abort, AbortResult, Depth, Progress, Report,
    helpers::expect::{expected, expected_one_of},
    recover_list,
};

/// Whatever the parser is, the list helper only needs its cursor.
pub trait HasCursor<'src, 'a> {
    fn cursor(&mut self) -> &mut Cursor<'src, 'a, Fault>;

    /// The recursion guard of this parse.
    fn depth(&mut self) -> &mut Depth;

    /// Runs `f` one nesting level deeper. Beyond `MAX_DEPTH` it records "nested too deeply" and returns
    /// `Abort` without running `f`. Wrap every recursive production (`expr`, `ty`, `block`) in this.
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> AbortResult<T>) -> AbortResult<T>
    where
        Self: Sized,
    {
        if !self.depth().try_enter() {
            let span = self.cursor().span();
            let kind = FaultKind::Custom("nested too deeply".into());
            return Err(self.cursor().faults_mut().error(kind, span));
        }

        let result = f(self);
        self.depth().leave();
        result
    }
}

/// Parses `open item (, item)* [,] close`, with `item` called once per element, positioned on its first token.
///
/// Rules (GRAMMAR 1.2):
/// - items are separated by `,`; a trailing `,` is optional;
/// - **a newline before the closer requires the previous token to be `,`** (or the opener): the fault is
///   recorded, the list still closes;
/// - newlines after `,` and after the opener are free (the item parser must not look at `nl_before` of its
///   first token).
///
/// Recovery is per item: when `item` returns `Abort` (its fault is already recorded) the list skips to the
/// next `,` or closer and carries on, so one bad item does not lose the others. The failed item is left out
/// of the result, so an `Ok` list can be shorter than the source; check `Diagnostics` for errors.
///
/// Returns `Err(Abort)` only when the list itself is broken: the opener is missing, or the file / an
/// enclosing closer ends it before `close`. In that case the closer is not consumed.
pub fn list<'src, 'a, P, T>(
    parser: &mut P,
    open: Symbol,
    close: Symbol,
    mut item: impl FnMut(&mut P) -> AbortResult<T>,
) -> AbortResult<Vec<T>>
where
    P: HasCursor<'src, 'a>,
{
    if !parser.cursor().eat_symbol(open) {
        return Err(expected(parser.cursor(), open.as_str()));
    }

    let mut items = vec![];
    // the previous token is the opener or a `,` (what the newline rule asks for)
    let mut after_separator = true;
    let mut progress = Progress::new(parser.cursor());

    loop {
        let cursor = parser.cursor();
        if at_close(cursor, close) {
            // the newline rule is for brackets; a `>` may sit anywhere
            if cursor.endline_before() && !after_separator && close != Symbol::Greater {
                let span = cursor.span();
                let kind = format!("newline before `{}` needs a trailing `,`", close.as_str());
                let _ = cursor
                    .faults_mut()
                    .error(FaultKind::Custom(kind.into()), span);
            }

            eat_close(cursor, close);
            return Ok(items);
        }

        if cursor.at_endfile() || is_closer(cursor.kind()) {
            // unclosed, or an enclosing closer: the list ends here and the caller recovers
            return Err(expected(cursor, close.as_str()));
        }

        match item(parser) {
            Ok(value) => {
                items.push(value);
                after_separator = false;
            }
            Err(Abort) => {
                recover_list(parser.cursor(), close);
                after_separator = false;
            }
        }

        let cursor = parser.cursor();
        if cursor.eat_symbol(Symbol::Comma) {
            after_separator = true;
        } else if !at_close(cursor, close) && !cursor.at_endfile() && !is_closer(cursor.kind()) {
            // two items without a comma: `f(1 2)`
            let _ = expected_one_of(cursor, close.as_str());
            recover_list(cursor, close);
            if cursor.eat_symbol(Symbol::Comma) {
                after_separator = true;
            }
        }

        progress.ensure(parser.cursor());
    }
}

/// `close` is next. For `>` that includes the first half of a `>>` (nested generics).
fn at_close(cursor: &Cursor<'_, '_, Fault>, close: Symbol) -> bool {
    if close == Symbol::Greater {
        cursor.at_closing_angle()
    } else {
        cursor.at_symbol(close)
    }
}

fn eat_close(cursor: &mut Cursor<'_, '_, Fault>, close: Symbol) {
    if close == Symbol::Greater {
        cursor.eat_closing_angle();
    } else {
        cursor.bump();
    }
}

fn is_closer(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Symbol(Symbol::RoundClose | Symbol::SquareClose | Symbol::CurlyClose)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokenizer::token::TokenKind;
    use utils::{collections::shared_str::SharedStrFactory, span::FileId};

    struct Host<'src, 'a> {
        cur: Cursor<'src, 'a, Fault>,
        depth: Depth,
    }
    impl<'src, 'a> HasCursor<'src, 'a> for Host<'src, 'a> {
        fn cursor(&mut self) -> &mut Cursor<'src, 'a, Fault> {
            &mut self.cur
        }

        fn depth(&mut self) -> &mut Depth {
            &mut self.depth
        }
    }

    /// An item is one identifier (its text); anything else is an error at that token.
    fn ident(p: &mut Host) -> AbortResult<String> {
        match p.cur.kind().clone() {
            TokenKind::Ident(ident) => {
                p.cur.bump();
                Ok(ident.str.to_string())
            }
            other => {
                let kind = FaultKind::ExpectedIdent(other);
                let span = p.cur.span();
                Err(p.cur.faults_mut().error(kind, span))
            }
        }
    }

    /// Runs the list over `src` (which starts with the opener). Returns the result, the number of faults
    /// and the text of the tokens that are left.
    fn run(src: &str) -> (AbortResult<Vec<String>>, usize, String) {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<Fault> = vec![];
        let (result, left) = {
            let cur = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
            let mut host = Host {
                cur,
                depth: Depth::new(),
            };
            let result = list(&mut host, Symbol::RoundOpen, Symbol::RoundClose, ident);
            let mut left = vec![];
            while !host.cur.at_endfile() {
                left.push(host.cur.bump().kind.to_string());
            }
            (result, left.join(" "))
        };
        (result, faults.len(), left)
    }

    fn ok(src: &str) -> Vec<String> {
        let (result, faults, left) = run(src);
        assert_eq!(faults, 0, "{src}");
        assert_eq!(left, "", "{src}");
        result.unwrap_or_default()
    }

    fn items(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn empty_and_single() {
        assert_eq!(ok("()"), items(&[]));
        assert_eq!(ok("(a)"), items(&["a"]));
    }

    #[test]
    fn items_with_and_without_trailing_comma_on_one_line() {
        assert_eq!(ok("(a, b, c)"), items(&["a", "b", "c"]));
        assert_eq!(ok("(a, b, c,)"), items(&["a", "b", "c"]));
        assert_eq!(ok("(a,)"), items(&["a"]));
    }

    #[test]
    fn newline_after_the_opener_and_after_commas_is_free() {
        assert_eq!(ok("(\na,\nb)"), items(&["a", "b"]));
        assert_eq!(ok("(\n\na\n,\nb)"), items(&["a", "b"]));
    }

    #[test]
    fn closer_on_its_own_line_after_a_trailing_comma_is_fine() {
        assert_eq!(ok("(\n a,\n b,\n)"), items(&["a", "b"]));
    }

    #[test]
    fn closer_on_its_own_line_after_the_opener_is_fine() {
        assert_eq!(ok("(\n)"), items(&[]));
    }

    #[test]
    fn newline_before_the_closer_without_a_comma_is_one_fault_but_the_list_closes() {
        let (result, faults, left) = run("(\n a,\n b\n) rest");
        assert_eq!(result.unwrap_or_default(), items(&["a", "b"]));
        assert_eq!(faults, 1);
        assert_eq!(left, "rest");
    }

    #[test]
    fn missing_comma_between_items_is_one_fault_and_keeps_the_good_items() {
        let (result, faults, left) = run("(a b, c)");
        assert_eq!(faults, 1);
        assert_eq!(left, "");
        // `a` parsed, `b` was skipped by recovery, `c` parsed
        assert_eq!(result.unwrap_or_default(), items(&["a", "c"]));
    }

    #[test]
    fn a_bad_item_does_not_lose_the_others() {
        let (result, faults, left) = run("(a, 1, c)");
        assert_eq!(faults, 1);
        assert_eq!(left, "");
        assert_eq!(result.unwrap_or_default(), items(&["a", "c"]));
    }

    #[test]
    fn a_bad_item_with_nested_commas_is_skipped_as_a_whole() {
        let (result, faults, _) = run("(a, [1, 2], c)");
        assert_eq!(faults, 1);
        assert_eq!(result.unwrap_or_default(), items(&["a", "c"]));
    }

    #[test]
    fn empty_slots_are_faults() {
        let (result, faults, _) = run("(, a)");
        assert_eq!(faults, 1);
        assert_eq!(result.unwrap_or_default(), items(&["a"]));
        let (result, faults, _) = run("(a,, b)");
        assert_eq!(faults, 1);
        assert_eq!(result.unwrap_or_default(), items(&["a", "b"]));
    }

    #[test]
    fn unclosed_list_is_an_error_and_stops_at_the_end() {
        let (result, faults, left) = run("(a, b");
        assert_eq!(result, Err(Abort));
        assert_eq!(faults, 1);
        assert_eq!(left, "");
    }

    #[test]
    fn an_enclosing_closer_ends_the_list_without_being_consumed() {
        let (result, faults, left) = run("(a, b } c");
        assert_eq!(result, Err(Abort));
        assert_eq!(faults, 1);
        assert_eq!(left, "} c");
    }

    #[test]
    fn missing_opener_is_an_error_and_consumes_nothing() {
        let (result, faults, left) = run("a, b)");
        assert_eq!(result, Err(Abort));
        assert_eq!(faults, 1);
        assert_eq!(left, "a , b )");
    }

    #[test]
    fn lists_nest() {
        fn nested(p: &mut Host) -> AbortResult<Vec<String>> {
            list(p, Symbol::RoundOpen, Symbol::RoundClose, ident)
        }

        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<Fault> = vec![];
        let cur = Cursor::new(b"((a, b), (c))", FileId::ERROR, &mut factory, &mut faults);
        let mut host = Host {
            cur,
            depth: Depth::new(),
        };
        let result = list(&mut host, Symbol::RoundOpen, Symbol::RoundClose, nested);
        assert_eq!(
            result.unwrap_or_default(),
            vec![items(&["a", "b"]), items(&["c"])]
        );
        assert!(host.cur.at_endfile());
    }

    #[test]
    fn other_delimiters() {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<Fault> = vec![];
        let cur = Cursor::new(b"[a, b]", FileId::ERROR, &mut factory, &mut faults);
        let mut host = Host {
            cur,
            depth: Depth::new(),
        };
        let result = list(&mut host, Symbol::SquareOpen, Symbol::SquareClose, ident);
        assert_eq!(result.unwrap_or_default(), items(&["a", "b"]));
    }

    #[test]
    fn terminates_on_garbage() {
        for src in [
            "(,,,,)",
            "(1 2 3 4)",
            "(a b c d",
            "()))",
            "((((",
            "(a,\n,\n)",
            "(;;;)",
            "(} } })",
        ] {
            let (_, faults, _) = run(src);
            assert!(faults < 100, "{src}");
        }
    }
}
