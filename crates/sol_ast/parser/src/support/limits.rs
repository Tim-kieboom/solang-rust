#[cfg(test)]
use ast::FaultKind;
use tokenizer::{Cursor, error::TokenFault};
#[cfg(test)]
use utils::span::Span;

#[cfg(test)]
use crate::{AbortResult, Diagnostics, Report};

/// Deepest nesting of `expr` / `ty` / `block` before the parser gives up with a fault instead of overflowing
/// the stack.
pub(super) const MAX_DEPTH: u32 = 256;

/// Recursion guard. Call [`Depth::enter`] at the top of every recursive production and [`Depth::leave`]
/// on every way out of it (the `?`-safe way is one wrapper function, `Parser::nested`).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Depth {
    level: u32,
}

impl Depth {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub(crate) fn level(&self) -> u32 {
        self.level
    }

    /// Enters one nesting level. Beyond [`MAX_DEPTH`] it records "nested too deeply" and returns `Abort`
    /// (without entering, so the caller must not call `leave`).
    #[cfg(test)]
    pub(crate) fn enter(&mut self, diag: &mut Diagnostics, span: Span) -> AbortResult<()> {
        if self.level >= MAX_DEPTH {
            let kind = FaultKind::NestedTooDeeply;
            return Err(diag.error(kind, span));
        }

        self.level += 1;
        Ok(())
    }

    /// Like [`Depth::enter`] without recording a fault: `false` when the limit is reached (nothing entered).
    pub(crate) fn try_enter(&mut self) -> bool {
        if self.level >= MAX_DEPTH {
            return false;
        }

        self.level += 1;
        true
    }

    pub(crate) fn leave(&mut self) {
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
pub(crate) struct Progress {
    last: usize,
}

impl Progress {
    pub(crate) fn new<F: From<TokenFault>>(cursor: &Cursor<'_, '_, F>) -> Self {
        Self {
            last: cursor.position(),
        }
    }

    /// Returns `true` when the cursor advanced since the last call (or since `new`).
    pub(crate) fn ensure<F: From<TokenFault>>(&mut self, cursor: &mut Cursor<'_, '_, F>) -> bool {
        let advanced = cursor.position() != self.last;
        if !advanced && !cursor.at_endfile() {
            debug_assert!(false, "parser loop made no progress at {}", cursor.span());
            cursor.bump();
        }

        self.last = cursor.position();
        advanced
    }
}
