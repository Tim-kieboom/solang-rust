use crate::{Abort, AbortResult, Depth, FaultCursor, Report, support::list::*};
use ast::{Fault, FaultKind};
use tokenizer::{
    Cursor,
    token::{TokenKind, symbol::Symbol},
};
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

struct Host<'source, 'sinks> {
    cur: FaultCursor<'source, 'sinks>,
    depth: Depth,
}
impl<'source, 'sinks> HasCursor<'source, 'sinks> for Host<'source, 'sinks> {
    fn cursor(&mut self) -> &mut FaultCursor<'source, 'sinks> {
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
            let kind = FaultKind::ExpectedIdent(other.to_string().into());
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
