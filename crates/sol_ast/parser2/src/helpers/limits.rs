use ast::FaultKind;
use tokenizer::{Cursor, error::TokenFault};
use utils::span::Span;

use crate::{AbortResult, Diagnostics, Report};

/// Deepest nesting of `expr` / `ty` / `block` before the parser gives up with a fault instead of overflowing
/// the stack.
pub const MAX_DEPTH: u32 = 256;

/// Recursion guard. Call [`Depth::enter`] at the top of every recursive production and [`Depth::leave`]
/// on every way out of it (the `?`-safe way is one wrapper function, `Parser::nested`).
#[derive(Debug, Default, Clone, Copy)]
pub struct Depth {
    level: u32,
}

impl Depth {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn level(&self) -> u32 {
        self.level
    }

    /// Enters one nesting level. Beyond [`MAX_DEPTH`] it records "nested too deeply" and returns `Abort`
    /// (without entering, so the caller must not call `leave`).
    pub fn enter(&mut self, diag: &mut Diagnostics, span: Span) -> AbortResult<()> {
        if self.level >= MAX_DEPTH {
            let kind = FaultKind::Custom("nested too deeply".into());
            return Err(diag.error(kind, span));
        }

        self.level += 1;
        Ok(())
    }

    /// Like [`Depth::enter`] without recording a fault: `false` when the limit is reached (nothing entered).
    pub fn try_enter(&mut self) -> bool {
        if self.level >= MAX_DEPTH {
            return false;
        }

        self.level += 1;
        true
    }

    pub fn leave(&mut self) {
        debug_assert!(self.level > 0, "Depth::leave without enter");
        self.level = self.level.saturating_sub(1);
    }
}

/// Loop progress guard: a loop in the parser that consumed nothing in one iteration would never end.
///
/// ```ignore
/// let mut progress = Progress::new(&cursor);
/// while !cursor.at_eof() && !at_closer {
///     parse_one(..);
///     progress.ensure(&mut cursor);   // last statement of the body
/// }
/// ```
///
/// Debug builds panic (a parser bug: find it in the first test run); release builds force one `bump` so the
/// loop still terminates.
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    last: usize,
}

impl Progress {
    pub fn new<F: From<TokenFault>>(cursor: &Cursor<'_, '_, F>) -> Self {
        Self {
            last: cursor.position(),
        }
    }

    /// Returns `true` when the cursor advanced since the last call (or since `new`).
    pub fn ensure<F: From<TokenFault>>(&mut self, cursor: &mut Cursor<'_, '_, F>) -> bool {
        let advanced = cursor.position() != self.last;
        if !advanced && !cursor.at_endfile() {
            debug_assert!(false, "parser loop made no progress at {}", cursor.span());
            cursor.bump();
        }

        self.last = cursor.position();
        advanced
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Abort;
    use ast::Fault;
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
}
