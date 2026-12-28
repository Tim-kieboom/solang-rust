use std::collections::VecDeque;

use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, Span, SpanLine},
};

use crate::{
    Lexer,
    error::TokenFault,
    lexer::format::{self, FormatPiece, Hole},
    token::{Doc, Token, TokenKind, symbol::Symbol},
};

/// Lazy, forward-only token buffer over the [`Lexer`] (see `docs/PARSER_DESIGN.md`, section 3).
///
/// Invariant: `buf[0]` always exists (the current token), so reading it never lexes. Lookahead beyond the
/// current token lexes on demand and keeps the tokens in the buffer, so every token is lexed exactly once.
/// There is no snapshot/restore: tokens only leave the buffer by being consumed.
///
/// Lexical errors never stop lexing: the fault is pushed to `faults` and an `Invalid` token takes its place.
pub(crate) struct TokenBuffer<'src, 'a, F: From<TokenFault>> {
    lexer: Lexer<'src>,
    factory: &'a mut SharedStrFactory,
    faults: &'a mut Vec<F>,
    buffer: VecDeque<Token>,
    /// Span of the last consumed token (`None` before the first `bump`).
    prev: Option<Span>,
    /// Number of tokens consumed so far (`EndFile` is never consumed, so this stops there).
    consumed: usize,
    /// Number of tokens lexed so far, doc comments excluded. `lexed - buf.len()` is the index of the current
    /// token, and it does not change when `split_shift_right` splits a token.
    lexed: usize,
    /// Doc comments, each with the index of the token it precedes.
    docs: VecDeque<(usize, Doc)>,
}

impl<'src, 'a, F: From<TokenFault>> TokenBuffer<'src, 'a, F> {
    pub fn new(
        source: &'src [u8],
        file: FileId,
        factory: &'a mut SharedStrFactory,
        faults: &'a mut Vec<F>,
    ) -> Self {
        let mut this = Self {
            lexer: Lexer::new(source, file),
            factory,
            faults,
            buffer: VecDeque::with_capacity(4),
            prev: None,
            consumed: 0,
            lexed: 0,
            docs: VecDeque::new(),
        };
        this.lex_one();
        this
    }

    /// The tokens of the `{..}` of an f-string of this file, with the same strings and faults.
    pub fn hole(&mut self, hole: &Hole) -> TokenBuffer<'src, '_, F> {
        let source = &self.lexer.source()[..hole.end];
        let lexer = Lexer::at(source, self.lexer.file(), hole.start, hole.position);
        let mut inner = TokenBuffer {
            lexer,
            factory: self.factory,
            faults: self.faults,
            buffer: VecDeque::with_capacity(4),
            prev: None,
            consumed: 0,
            lexed: 0,
            docs: VecDeque::new(),
        };
        inner.lex_one();
        inner
    }

    pub fn format_pieces(&mut self, span: Span, length: usize) -> Vec<FormatPiece> {
        let (source, file) = (self.lexer.source(), self.lexer.file());
        format::pieces(source, file, span, length, self.faults)
    }

    pub fn current(&self) -> &Token {
        // invariant: never empty
        &self.buffer[0]
    }

    /// Number of tokens consumed so far. Strictly grows on every real `bump`, so it measures progress.
    pub fn consumed(&self) -> usize {
        self.consumed
    }

    pub fn docs_position(&self) -> usize {
        self.lexed - self.buffer.len()
    }

    /// The first doc comment that has not been taken yet; it stays.
    pub fn front_doc(&self) -> Option<&Doc> {
        self.docs.front().map(|(_, doc)| doc)
    }

    /// Pops and returns the doc comment in front of the current token (`EndFile` included, so docs that
    /// dangle at the end of the file are found).
    pub fn pop_front_doc_at(&mut self, position: usize) -> Option<Doc> {
        if self.docs.front()?.0 > position {
            return None;
        }

        self.docs.pop_front().map(|(_, doc)| doc)
    }

    /// Pops and returns the doc comment in front of the current token (`EndFile` included, so docs that
    /// dangle at the end of the file are found).
    pub fn pop_front_doc(&mut self) -> Option<Doc> {
        self.docs.pop_front().map(|(_, doc)| doc)
    }

    /// Removes and returns the doc comments in front of the current token (`EndFile` included, so docs that
    /// dangle at the end of the file are found), in source order.
    pub fn take_docs(&mut self) -> Vec<Doc> {
        let current = self.lexed - self.buffer.len();
        let mut taken = Vec::new();
        while let Some((target, _)) = self.docs.front() {
            if *target > current {
                break;
            }
            if let Some((_, doc)) = self.docs.pop_front() {
                taken.push(doc);
            }
        }
        taken
    }

    pub fn prev_span(&self) -> Option<Span> {
        self.prev
    }

    /// The token `n` places ahead (`0` is the current token), lexing as needed.
    /// Clamps to the `EndFile` token when the file ends sooner.
    pub fn nth(&mut self, n: usize) -> &Token {
        while self.buffer.len() <= n && !self.ends_with_eof() {
            self.lex_one();
        }

        let index = n.min(self.buffer.len() - 1);
        &self.buffer[index]
    }

    /// Consumes and returns the current token. Never moves past `EndFile`: at the end it returns a copy of
    /// the `EndFile` token and stays there.
    pub fn bump(&mut self) -> Token {
        if self.buffer.len() == 1 && self.ends_with_eof() {
            return self.buffer[0].clone();
        }

        // `buf` is not empty (invariant), and holds a token after `EndFile` never
        let token = match self.buffer.pop_front() {
            Some(token) => token,
            None => return self.buffer[0].clone(),
        };

        self.prev = Some(token.span);
        self.consumed += 1;
        if self.buffer.is_empty() {
            self.lex_one();
        }
        token
    }

    /// If the current token is `>>`, consumes its first `>` and leaves the second `>` as the current token
    /// (nested generics: `Map<str, List<int>>`). Returns the consumed `>`; `None` (and nothing happens) for any
    /// other current token. Counts as one consumed token, and the remaining `>` touches whatever follows.
    pub fn split_shift_right(&mut self) -> Option<Token> {
        let current = &self.buffer[0];
        if !matches!(current.kind, TokenKind::Symbol(Symbol::ShiftRight)) {
            return None;
        }

        let mut first = current.clone();
        let mut second = current.clone();
        let middle = SpanLine {
            line: first.span.start.line,
            offset: first.span.start.offset + 1,
        };
        first.kind = TokenKind::Symbol(Symbol::Greater);
        first.span.end = middle;
        second.kind = TokenKind::Symbol(Symbol::Greater);
        second.span.start = middle;
        second.nl_before = false;

        self.prev = Some(first.span);
        self.consumed += 1;
        self.buffer[0] = second;
        Some(first)
    }

    pub fn faults_mut(&mut self) -> &mut Vec<F> {
        self.faults
    }

    pub fn factory_mut(&mut self) -> &mut SharedStrFactory {
        self.factory
    }

    fn ends_with_eof(&self) -> bool {
        matches!(
            self.buffer.back().map(|t| &t.kind),
            Some(TokenKind::EndFile)
        )
    }

    /// Lexes the next token for the parser.
    ///
    /// Doc comments do not enter the buffer: they are queued in `docs` (see [`Self::take_docs`]); a line
    /// break in front of one still counts for the token after it.
    fn lex_one(&mut self) {
        let mut newline = false;
        let mut token = loop {
            let token = self.lexer.next(self.factory, self.faults);
            newline |= token.nl_before;
            match token.kind {
                TokenKind::DocComment(doc) => self.docs.push_back((
                    self.lexed,
                    Doc {
                        kind: doc.kind,
                        text: doc.text,
                        span: token.span,
                    },
                )),
                _ => break token,
            }
        };

        token.nl_before = newline;
        self.lexed += 1;
        self.buffer.push_back(token);
    }
}
