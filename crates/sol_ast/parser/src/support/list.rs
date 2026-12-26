//! The delimited-list helper: the comma / closer / newline rules of GRAMMAR 1.2, written once.
//!
//! Everything comma-separated (args, params, array/tuple/struct literals, enum variants, generics) goes
//! through [`list`]. If this is right, every list in the language is right.

use super::recover::is_close;

use tokenizer::{Cursor, token::symbol::Symbol};

use crate::{
    Abort, AbortResult, Depth, Fault, FaultCursor, FaultKind, Progress, Report, recover_list,
    support::expect::{expected, expected_one_of},
};

/// Whatever the parser is, the list helper only needs its cursor.
pub(crate) trait HasCursor<'source, 'sinks> {
    fn cursor(&mut self) -> &mut FaultCursor<'source, 'sinks>;

    /// The recursion guard of this parse.
    fn depth(&mut self) -> &mut Depth;

    /// The expression that is the length of an array type. A host that parses no expressions has none.
    fn array_length(&mut self) -> AbortResult<ast::ExpressionId> {
        let span = self.cursor().span();
        let kind = FaultKind::ExpectedArrayLength;
        Err(self.cursor().faults_mut().error(kind, span))
    }

    /// The language of the file: gol adds a few forms to sol's syntax.
    fn language(&self) -> ast::Language {
        ast::Language::Sol
    }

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
/// of the result, so an `Ok` list can be shorter than the source; check the faults for errors.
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
    list_ending(
        parser,
        open,
        close,
        &mut (),
        |parser, _| item(parser),
        |_| false,
    )
}

/// [`list`] with a state the items share (`state`): when `ends_list(state)` is true after an item (a `..` rest
/// marker), the newline rule does not ask for a `,` after it. The state is a parameter, not captured by both
/// closures, so that the items can change it.
pub(crate) fn list_ending<'source, 'sinks, P, T, S>(
    parser: &mut P,
    open: Symbol,
    close: Symbol,
    state: &mut S,
    mut item: impl FnMut(&mut P, &mut S) -> AbortResult<T>,
    ends_list: impl Fn(&S) -> bool,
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
    // an item that failed has been reported already; the newline rule adds nothing to that
    let mut item_failed = false;
    let mut progress = Progress::new(parser.cursor());

    loop {
        let cursor = parser.cursor();
        if at_close(cursor, close) {
            // the newline rule is for brackets; a `>` may sit anywhere
            if cursor.endline_before()
                && !after_separator
                && !item_failed
                && close != Symbol::Greater
            {
                let span = cursor.span();
                let kind = FaultKind::NewlineBeforeCloser(close.as_str().into());
                let _ = cursor.faults_mut().error(kind, span);
            }

            eat_close(cursor, close);
            return Ok(items);
        }

        if cursor.at_endfile() || is_close(cursor.kind()) {
            // unclosed, or an enclosing closer: the list ends here and the caller recovers. After a fault of
            // the last item that is the same mistake
            return Err(match item_failed {
                true => Abort,
                false => expected(cursor, close.as_str()),
            });
        }

        match item(parser, state) {
            Ok(value) => {
                items.push(value);
                item_failed = false;
            }
            Err(Abort) => {
                recover_list(parser.cursor(), close);
                item_failed = true;
            }
        }

        let found = separator(parser.cursor(), close);
        item_failed |= found == Separator::Wrong;
        after_separator = found == Separator::Comma || ends_list(state);
        progress.ensure(parser.cursor());
    }
}

/// What follows an item.
#[derive(PartialEq, Eq)]
enum Separator {
    Comma,
    /// the closer, or what ends the list without it
    End,
    /// something else, which is reported
    Wrong,
}

/// After an item: eats the `,`. Two items without a comma (`f(1 2)`) are a fault, and the list skips to the
/// next `,` or the closer.
fn separator(cursor: &mut FaultCursor, close: Symbol) -> Separator {
    if cursor.eat_symbol(Symbol::Comma) {
        return Separator::Comma;
    }

    if at_close(cursor, close) || cursor.at_endfile() || is_close(cursor.kind()) {
        return Separator::End;
    }

    let _ = expected_one_of(cursor, close.as_str());
    recover_list(cursor, close);
    cursor.eat_symbol(Symbol::Comma);
    Separator::Wrong
}

/// `close` is next. For `>` that includes the first half of a `>>` (nested generics).
fn at_close(cursor: &Cursor<'_, '_, Fault>, close: Symbol) -> bool {
    if close == Symbol::Greater {
        cursor.at_closing_angle()
    } else {
        cursor.at_symbol(close)
    }
}

fn eat_close(cursor: &mut FaultCursor, close: Symbol) {
    if close == Symbol::Greater {
        cursor.eat_closing_angle();
    } else {
        cursor.bump();
    }
}
