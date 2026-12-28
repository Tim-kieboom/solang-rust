use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, Span},
};

use crate::{
    buffer::TokenBuffer,
    error::TokenFault,
    lexer::format::{FormatPiece, Hole},
    token::{Doc, Token, TokenKind, keyword::Keyword, symbol::Symbol},
};

pub struct DocsPosition(usize);

/// Pure token access for the parser: no AST, no diagnostics policy (see `docs/PARSER_DESIGN.md`, 4.1).
///
/// Reading the current token is `&self` and never lexes. Lookahead (`nth`, `matching_close`) takes `&mut self`
/// because it may lex into the buffer, but it never moves the position, so a function that consumed nothing
/// provably left the parse unchanged. There is no snapshot and no restore.
///
/// The cursor is the single owner of the string factory and the fault list; the parser reaches them through
/// [`Cursor::factory_mut`] and [`Cursor::faults_mut`].
pub struct Cursor<'src, 'a, F: From<TokenFault>> {
    buf: TokenBuffer<'src, 'a, F>,
}

impl<'src, 'a, F: From<TokenFault>> Cursor<'src, 'a, F> {
    pub fn new(
        source: &'src [u8],
        file: FileId,
        factory: &'a mut SharedStrFactory,
        faults: &'a mut Vec<F>,
    ) -> Self {
        Self {
            buf: TokenBuffer::new(source, file, factory, faults),
        }
    }

    /// A cursor over the `{..}` of an f-string of this file.
    pub fn hole(&mut self, hole: &Hole) -> Cursor<'src, '_, F> {
        Cursor {
            buf: self.buf.hole(hole),
        }
    }

    pub fn format_pieces(&mut self, span: Span, length: usize) -> Vec<FormatPiece> {
        self.buf.format_pieces(span, length)
    }

    // current token

    pub fn token(&self) -> &Token {
        self.buf.current()
    }

    pub fn kind(&self) -> &TokenKind {
        &self.token().kind
    }

    pub fn span(&self) -> Span {
        self.token().span
    }

    /// A newline sits between the previous token and the current one.
    pub fn endline_before(&self) -> bool {
        self.token().nl_before
    }

    pub fn at_endfile(&self) -> bool {
        matches!(self.kind(), TokenKind::EndFile)
    }

    /// Number of tokens consumed so far; unchanged by lookahead and by `bump` at `EndFile`.
    pub fn position(&self) -> usize {
        self.buf.consumed()
    }

    /// Span of the last consumed token (`None` before the first `bump`).
    pub fn prev_span(&self) -> Option<Span> {
        self.buf.prev_span()
    }

    /// The current token starts exactly where the previous one ended (the tight-generics rule).
    pub fn touches_prev(&self) -> bool {
        self.prev_span()
            .is_some_and(|prev| prev.end == self.span().start)
    }

    pub fn at(&self, kind: &TokenKind) -> bool {
        self.kind() == kind
    }

    pub fn at_symbol(&self, symbol: Symbol) -> bool {
        matches!(self.kind(), TokenKind::Symbol(s) if *s == symbol)
    }

    // consuming

    pub fn pop_doc_inner_only(&mut self) -> Option<Doc> {
        if self.buf.front_doc()?.is_inner() {
            self.buf.pop_front_doc()
        } else {
            None
        }
    }

    pub fn docs_position(&self) -> DocsPosition {
        DocsPosition(self.buf.docs_position())
    }

    pub fn pop_doc_at(&mut self, position: &DocsPosition) -> Option<Doc> {
        self.buf.pop_front_doc_at(position.0)
    }

    pub fn take_docs(&mut self) -> Vec<Doc> {
        self.buf.take_docs()
    }

    /// Consumes the current token. Never moves past `EndFile`.
    pub fn bump(&mut self) -> Token {
        self.buf.bump()
    }

    /// Consumes the current token, which the caller has already checked is `expected`. In release this is
    /// `bump`; in debug it asserts the token, so a wrong assumption is caught at the call site.
    pub fn bump_expect(&mut self, expected: &TokenKind) -> Token {
        debug_assert!(
            self.at(expected),
            "bump_expect: expected {expected:?}, found {:?}",
            self.kind()
        );
        self.bump()
    }

    /// [`Cursor::bump_expect`] for a symbol.
    pub fn bump_symbol(&mut self, symbol: Symbol) -> Token {
        self.bump_expect(&TokenKind::Symbol(symbol))
    }

    /// [`Cursor::bump_expect`] for a keyword.
    pub fn bump_keyword(&mut self, keyword: Keyword) -> Token {
        self.bump_expect(&TokenKind::Keyword(keyword))
    }

    /// Consumes the current token if it is `kind`.
    pub fn eat(&mut self, kind: &TokenKind) -> bool {
        let found = self.at(kind);
        if found {
            self.bump();
        }
        found
    }

    pub fn eat_symbol(&mut self, symbol: Symbol) -> bool {
        let found = self.at_symbol(symbol);
        if found {
            self.bump();
        }
        found
    }

    /// The current token closes one level of type arguments: `>` or `>>`.
    pub fn at_closing_angle(&self) -> bool {
        self.at_symbol(Symbol::Greater) || self.at_symbol(Symbol::ShiftRight)
    }

    /// Consumes one closing `>`: a `>` is bumped, a `>>` is split and only its first half is consumed.
    pub fn eat_closing_angle(&mut self) -> bool {
        if self.at_symbol(Symbol::Greater) {
            self.bump();
            true
        } else {
            self.buf.split_shift_right().is_some()
        }
    }

    // lookahead

    /// The token `n` places ahead (`0` is the current token). Clamps to `EndFile`.
    pub fn nth(&mut self, n: usize) -> &Token {
        self.buf.nth(n)
    }

    /// Token `later` starts exactly where token `earlier` ends (both are lookahead indices, `0` is current).
    pub fn touches_nth(&mut self, earlier: usize, later: usize) -> bool {
        let end = self.buf.nth(earlier).span.end;
        self.buf.nth(later).span.start == end
    }

    /// If the current token opens `(`, `[` or `{`, the lookahead index `n` such that `nth(n)` is its matching
    /// closer. `None` when the current token is not an opener or the file ends first.
    ///
    /// Nesting is counted over all three bracket kinds together, so a mismatched closer is not detected here
    /// (the parser reports it when it consumes the tokens). The scanned tokens stay buffered.
    pub fn matching_close(&mut self) -> Option<usize> {
        self.matching_close_from(0)
    }

    /// Like [`Cursor::matching_close`], for the opener at lookahead index `from`.
    pub fn matching_close_from(&mut self, from: usize) -> Option<usize> {
        if !is_open(&self.nth(from).kind) {
            return None;
        }

        let mut depth = 0usize;
        let mut n = from;
        loop {
            let kind = &self.nth(n).kind;
            if is_open(kind) {
                depth += 1;
            } else if is_close(kind) {
                depth -= 1;
                if depth == 0 {
                    return Some(n);
                }
            } else if matches!(kind, TokenKind::EndFile) {
                return None;
            }
            n += 1;
        }
    }

    // sinks owned by the cursor

    pub fn faults_mut(&mut self) -> &mut Vec<F> {
        self.buf.faults_mut()
    }

    pub fn factory_mut(&mut self) -> &mut SharedStrFactory {
        self.buf.factory_mut()
    }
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
