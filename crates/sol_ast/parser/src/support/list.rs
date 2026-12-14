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
    Abort, AbortResult, Depth, Progress, Report, recover_list,
    support::expect::{expected, expected_one_of},
};

/// Whatever the parser is, the list helper only needs its cursor.
pub(crate) trait HasCursor<'source, 'sinks> {
    fn cursor(&mut self) -> &mut Cursor<'source, 'sinks, Fault>;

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
            let kind = FaultKind::NestedTooDeeply;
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
pub(crate) fn list<'source, 'sinks, P, T>(
    parser: &mut P,
    open: Symbol,
    close: Symbol,
    mut item: impl FnMut(&mut P) -> AbortResult<T>,
) -> AbortResult<Vec<T>>
where
    P: HasCursor<'source, 'sinks>,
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
                let kind = FaultKind::NewlineBeforeCloser(close.as_str().into());
                let _ = cursor.faults_mut().error(kind, span);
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
