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
pub(crate) enum Scope {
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
pub(crate) fn recover_statement<F: From<TokenFault>>(
    cursor: &mut Cursor<'_, '_, F>,
    scope: Scope,
    start: usize,
) {
    skip(cursor, scope, start, |_| true);
}

/// Recovery in an item list: like [`recover_statement`], but a line start only ends the recovery when
/// `is_item_start` accepts that token (items may continue on a following line at depth 0).
pub(crate) fn recover_item<F: From<TokenFault>>(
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
pub(crate) fn recover_list<F: From<TokenFault>>(cursor: &mut Cursor<'_, '_, F>, close: Symbol) {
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
