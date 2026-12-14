use crate::support::limits::*;
use crate::{Abort, Diagnostics};
use ast::Fault;
use tokenizer::Cursor;
use utils::span::Span;
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

fn with<R>(src: &str, f: impl FnOnce(&mut Cursor<Fault>) -> R) -> R {
    let mut factory = SharedStrFactory::new();
    let mut faults: Vec<Fault> = vec![];
    let mut cursor = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
    f(&mut cursor)
}

#[test]
fn depth_allows_up_to_the_limit() {
    let mut diag = Diagnostics::new();
    let mut depth = Depth::new();
    for _ in 0..MAX_DEPTH {
        assert!(depth.enter(&mut diag, Span::new_error()).is_ok());
    }
    assert_eq!(depth.level(), MAX_DEPTH);
    assert!(diag.is_empty());
}

#[test]
fn depth_beyond_the_limit_is_one_fault_and_does_not_enter() {
    let mut diag = Diagnostics::new();
    let mut depth = Depth::new();
    for _ in 0..MAX_DEPTH {
        depth.enter(&mut diag, Span::new_error()).ok();
    }

    assert_eq!(depth.enter(&mut diag, Span::new_error()), Err(Abort));
    assert_eq!(depth.level(), MAX_DEPTH);
    assert_eq!(diag.len(), 1);
    assert!(diag[0].kind.to_string().contains("too deeply"));
}

#[test]
fn depth_leave_makes_room_again() {
    let mut diag = Diagnostics::new();
    let mut depth = Depth::new();
    for _ in 0..MAX_DEPTH {
        depth.enter(&mut diag, Span::new_error()).ok();
    }

    depth.leave();
    assert!(depth.enter(&mut diag, Span::new_error()).is_ok());
    assert!(diag.is_empty());
}

#[test]
fn progress_reports_advance() {
    with("a b c", |c| {
        let mut progress = Progress::new(c);
        c.bump();
        assert!(progress.ensure(c));
        c.bump();
        assert!(progress.ensure(c));
    });
}

#[test]
fn progress_at_end_of_file_is_not_a_bug() {
    with("a", |c| {
        c.bump();
        let mut progress = Progress::new(c);
        assert!(!progress.ensure(c)); // no bump needed, no panic: the loop ends on eof anyway
        assert!(c.at_endfile());
    });
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "no progress")]
fn progress_without_advance_panics_in_debug() {
    with("a b", |c| {
        let mut progress = Progress::new(c);
        progress.ensure(c);
    });
}

#[test]
fn lookahead_is_not_progress() {
    with("a b c", |c| {
        let before = c.position();
        c.nth(2);
        c.matching_close();
        assert_eq!(c.position(), before);
    });
}

#[test]
fn pos_counts_consumed_tokens_and_stops_at_eof() {
    with("a b", |c| {
        assert_eq!(c.position(), 0);
        c.bump();
        c.bump();
        assert_eq!(c.position(), 2);
        c.bump(); // at EndFile: nothing consumed
        assert_eq!(c.position(), 2);
    });
}
