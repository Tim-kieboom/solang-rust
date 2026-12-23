use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, Span},
};

use crate::{
    buffer::TokenBuffer,
    error::TokenFault,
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

#[cfg(test)]
mod tests {
    use crate::token::DocKind;

    use super::*;

    struct Fault(#[allow(unused)] TokenFault);
    impl From<TokenFault> for Fault {
        fn from(f: TokenFault) -> Self {
            Self(f)
        }
    }

    /// Runs `f` with a cursor over `src`, returning the number of faults at the end.
    fn with<R>(src: &str, f: impl FnOnce(&mut Cursor<Fault>) -> R) -> (R, usize) {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<Fault> = vec![];
        let result = {
            let mut cursor = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
            f(&mut cursor)
        };
        (result, faults.len())
    }

    fn sym(s: Symbol) -> TokenKind {
        TokenKind::Symbol(s)
    }

    #[test]
    fn docs_belong_to_the_token_after_them() {
        with("///a\n///b\nx\n///c\ny\n///dangling", |c| {
            assert_eq!(c.take_docs().len(), 2);
            assert!(c.take_docs().is_empty());
            c.bump();
            assert_eq!(c.take_docs().len(), 1);
            c.bump();
            assert!(c.at_endfile());
            assert_eq!(c.take_docs().len(), 1);
        });
    }

    #[test]
    fn docs_survive_lookahead() {
        with("x ///a\ny", |c| {
            c.nth(1);
            assert!(c.take_docs().is_empty());
            c.bump();
            assert_eq!(c.take_docs().len(), 1);
        });
    }

    #[test]
    fn docs_keep_their_kind_text_and_order() {
        with("//!top\n///one\n///two\nx", |c| {
            let docs: Vec<_> = c
                .take_docs()
                .into_iter()
                .map(|doc| (doc.kind, doc.text.to_string()))
                .collect();

            assert_eq!(
                docs,
                vec![
                    (DocKind::Inner, "top".to_string()),
                    (DocKind::Node, "one".to_string()),
                    (DocKind::Node, "two".to_string()),
                ]
            );
        });
    }

    #[test]
    fn a_file_without_docs_has_none() {
        with("a b c", |c| {
            assert!(c.take_docs().is_empty());
            c.bump();
            assert!(c.take_docs().is_empty());
        });
    }

    #[test]
    fn a_file_of_only_docs_dangles_at_the_end() {
        with("///a\n///b", |c| {
            assert!(c.at_endfile());
            assert_eq!(c.take_docs().len(), 2);
            assert!(c.take_docs().is_empty());
        });
    }

    #[test]
    fn four_slashes_are_a_plain_comment_not_a_doc() {
        with("//// plain\nx", |c| {
            assert!(c.take_docs().is_empty());
        });
    }

    #[test]
    fn docs_found_by_deep_lookahead_wait_for_their_token() {
        with("a b ///on_c\nc", |c| {
            c.nth(2);
            assert!(c.take_docs().is_empty());
            c.bump();
            assert!(c.take_docs().is_empty());
            c.bump();
            assert_eq!(c.take_docs().len(), 1);
        });
    }

    #[test]
    fn docs_stay_aligned_after_splitting_a_shift_right() {
        with("a >> ///on_b\nb", |c| {
            c.bump();
            c.nth(2);
            assert!(c.eat_closing_angle());
            assert!(c.take_docs().is_empty());
            c.bump();
            assert_eq!(c.take_docs().len(), 1);
        });
    }

    #[test]
    fn a_doc_still_counts_as_a_line_break_for_the_next_token() {
        with("a ///doc\nb", |c| {
            c.bump();
            assert!(c.endline_before());
        });
    }

    #[test]
    fn bumping_at_the_end_keeps_the_dangling_docs_available() {
        with("x\n///d", |c| {
            c.bump();
            c.bump();
            assert_eq!(c.take_docs().len(), 1);
        });
    }

    #[test]
    fn current_is_available_without_bumping() {
        with("a b", |c| {
            assert!(matches!(c.kind(), TokenKind::Ident(_)));
            assert!(c.prev_span().is_none());
            assert!(!c.touches_prev());
        });
    }

    #[test]
    fn bump_expect_consumes_the_expected_token() {
        with("+ b", |c| {
            c.bump_symbol(Symbol::Add);
            assert!(matches!(c.kind(), TokenKind::Ident(_)));
        });
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "bump_expect")]
    fn bump_expect_asserts_in_debug_when_the_token_differs() {
        with("a b", |c| {
            c.bump_symbol(Symbol::Add);
        });
    }

    #[test]
    fn bump_returns_the_current_token_and_moves_on() {
        with("a + b", |c| {
            let first = c.bump();
            assert!(matches!(first.kind, TokenKind::Ident(_)));
            assert!(c.at_symbol(Symbol::Add));
            assert_eq!(c.prev_span(), Some(first.span));
        });
    }

    #[test]
    fn bump_stops_at_end_of_file() {
        with("a", |c| {
            c.bump();
            assert!(c.at_endfile());
            for _ in 0..5 {
                assert!(matches!(c.bump().kind, TokenKind::EndFile));
                assert!(c.at_endfile());
            }
        });
    }

    #[test]
    fn empty_file_is_eof() {
        with("", |c| {
            assert!(c.at_endfile());
            assert!(matches!(c.bump().kind, TokenKind::EndFile));
        });
    }

    #[test]
    fn nth_looks_ahead_without_moving() {
        with("a + b", |c| {
            assert_eq!(c.nth(1).kind, sym(Symbol::Add));
            assert!(matches!(c.nth(2).kind, TokenKind::Ident(_)));
            assert!(matches!(c.kind(), TokenKind::Ident(_)));
            // bumping afterwards yields the same tokens, each lexed once
            c.bump();
            assert!(c.at_symbol(Symbol::Add));
        });
    }

    #[test]
    fn nth_clamps_to_end_of_file() {
        with("a", |c| {
            assert!(matches!(c.nth(1).kind, TokenKind::EndFile));
            assert!(matches!(c.nth(50).kind, TokenKind::EndFile));
            assert!(matches!(c.kind(), TokenKind::Ident(_)));
        });
    }

    #[test]
    fn eat_consumes_only_on_match() {
        with("a + b", |c| {
            assert!(!c.eat_symbol(Symbol::Add));
            assert!(matches!(c.kind(), TokenKind::Ident(_)));
            c.bump();
            assert!(c.eat_symbol(Symbol::Add));
            assert!(!c.eat(&sym(Symbol::Add)));
        });
    }

    #[test]
    fn nl_before_is_per_token() {
        with("a\nb c", |c| {
            assert!(!c.endline_before());
            c.bump();
            assert!(c.endline_before());
            c.bump();
            assert!(!c.endline_before());
        });
    }

    #[test]
    fn touches_prev_is_true_only_without_a_gap() {
        with("f<int> g <", |c| {
            c.bump(); // f
            assert!(c.touches_prev()); // `<`
            c.bump(); // <
            c.bump(); // int
            c.bump(); // >
            assert!(!c.touches_prev()); // `g` after a space
            c.bump(); // g
            assert!(!c.touches_prev()); // `<` after a space
        });
    }

    #[test]
    fn a_comment_or_newline_breaks_touching() {
        with("a/**/b\nc", |c| {
            c.bump();
            assert!(!c.touches_prev());
            c.bump();
            assert!(!c.touches_prev());
        });
    }

    #[test]
    fn matching_close_finds_the_closer() {
        with("(a, (b), c) d", |c| {
            // ( a , ( b ) , c )
            // 0 1 2 3 4 5 6 7 8
            assert_eq!(c.matching_close(), Some(8));
            assert!(matches!(c.nth(9).kind, TokenKind::Ident(_)));
            assert!(c.at_symbol(Symbol::RoundOpen)); // nothing moved
        });
    }

    #[test]
    fn matching_close_handles_mixed_brackets() {
        with("{ [a] (b) }", |c| {
            assert_eq!(c.matching_close(), Some(7));
        });
    }

    #[test]
    fn matching_close_is_none_when_unbalanced_or_not_an_opener() {
        with("(a (b)", |c| assert_eq!(c.matching_close(), None));
        with("a (b)", |c| assert_eq!(c.matching_close(), None));
    }

    #[test]
    fn matching_close_then_consuming_yields_the_same_tokens() {
        with("(a, b) c", |c| {
            let close = c.matching_close().unwrap();
            let mut seen = vec![];
            for _ in 0..=close {
                seen.push(c.bump().kind);
            }
            assert_eq!(seen.first(), Some(&sym(Symbol::RoundOpen)));
            assert_eq!(seen.last(), Some(&sym(Symbol::RoundClose)));
            assert!(matches!(c.kind(), TokenKind::Ident(_)));
        });
    }

    #[test]
    fn lexical_errors_become_invalid_tokens_and_faults() {
        let (kinds, faults) = with("a $ b", |c| {
            let mut kinds = vec![];
            while !c.at_endfile() {
                kinds.push(c.bump().kind);
            }
            kinds
        });
        assert_eq!(kinds.len(), 3);
        assert!(matches!(kinds[1], TokenKind::Invalid(_)));
        assert_eq!(faults, 1);
    }

    #[test]
    fn lookahead_lexes_each_fault_once() {
        let (_, faults) = with("a $ b", |c| {
            c.nth(2);
            c.nth(2);
            while !c.at_endfile() {
                c.bump();
            }
        });
        assert_eq!(faults, 1);
    }

    #[test]
    fn matching_close_from_a_later_opener() {
        with("a (b, [c]) d", |c| {
            assert_eq!(c.matching_close_from(0), None); // `a` is not an opener
            assert_eq!(c.matching_close_from(1), Some(7));
            assert_eq!(c.matching_close_from(4), Some(6));
            assert_eq!(c.matching_close_from(2), None);
        });
    }

    #[test]
    fn closing_angle_splits_a_shift_token() {
        with("a<b<c>>(d) >", |c| {
            c.bump(); // a
            c.bump(); // <
            c.bump(); // b
            c.bump(); // <
            c.bump(); // c, now `>>` is current
            assert!(c.at_symbol(Symbol::ShiftRight));
            assert!(c.at_closing_angle());
            let pos = c.position();

            assert!(c.eat_closing_angle()); // first half
            assert_eq!(c.position(), pos + 1);
            assert!(c.at_symbol(Symbol::Greater));
            assert!(c.touches_prev()); // the halves touch each other
            assert!(c.eat_closing_angle()); // second half
            assert!(c.at_symbol(Symbol::RoundOpen));
            assert!(c.touches_prev()); // and the second touches `(`
        });
    }

    #[test]
    fn closing_angle_on_a_plain_greater_and_on_other_tokens() {
        with("> a", |c| {
            assert!(c.eat_closing_angle());
            assert!(!c.at_closing_angle());
            assert!(!c.eat_closing_angle());
        });
    }

    #[test]
    fn range_example_from_the_grammar() {
        with("a[1..3]", |c| {
            assert_eq!(c.nth(1).kind, sym(Symbol::SquareOpen));
            c.bump();
            assert_eq!(c.matching_close(), Some(4));
        });
    }

    #[test]
    fn a_doc_comment_after_the_position_is_not_lost_by_asking_for_it_too_early() {
        with("a\n/// doc\nb", |c| {
            let before = c.docs_position();
            c.bump(); // a
            assert!(c.pop_doc_at(&before).is_none());
            assert!(c.pop_doc_at(&c.docs_position()).is_some());
        });
    }
}
