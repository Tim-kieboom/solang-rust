use crate::{
    error::TokenFault,
    lexer::LexerSnapshot,
    token::{Token, TokenKind},
};
use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, Span},
};
mod buffer;
mod cursor;
pub mod error;
mod lexer;
pub use buffer::TokenBuffer;
pub use cursor::Cursor;
pub use lexer::Lexer;
pub mod token;
pub mod visualize;

pub fn tokens<'src, F: From<TokenFault>>(
    source: &'src [u8],
    file: FileId,
    factory: &mut SharedStrFactory,
    faults: &mut Vec<F>,
) -> Result<TokenStream<'src>, F> {
    TokenStream::new(source, file, factory, faults)
}

pub struct Snapshot {
    lexer: LexerSnapshot,
    current: Token,
    pending: Option<Token>,
    prev_end: Span,
}

/// Legacy token stream for the old parser.
///
/// The lexer no longer produces [`TokenKind::EndLine`]; this adapter synthesizes one in front of every token
/// that has `nl_before`, so the old parser keeps working unchanged. Delete together with the old parser and
/// replace it by the lazy token buffer from `docs/PARSER_DESIGN.md`.
#[derive(Debug, Clone)]
pub struct TokenStream<'src> {
    lexer: Lexer<'src>,
    current: Token,
    /// The real token held back while a synthesized `EndLine` is current.
    pending: Option<Token>,
    /// Zero-width span at the end of the last real token, used for synthesized `EndLine` tokens.
    prev_end: Span,
    #[cfg(debug_assertions)]
    current_display: String,
}
impl<'src> TokenStream<'src> {
    pub fn new<F: From<TokenFault>>(
        source: &'src [u8],
        file: FileId,
        factory: &mut SharedStrFactory,
        faults: &mut Vec<F>,
    ) -> Result<Self, F> {
        let mut this = Self {
            lexer: Lexer::new(source, file),
            current: Token::new(TokenKind::EndLine, Span::new_error()),
            pending: None,
            prev_end: Span::new_error(),
            #[cfg(debug_assertions)]
            current_display: String::new(),
        };
        this.advance(factory, faults)?;
        Ok(this)
    }

    pub fn save_snapshot(&self) -> Snapshot {
        Snapshot {
            lexer: self.lexer.save_snapshot(),
            current: self.current.clone(),
            pending: self.pending.clone(),
            prev_end: self.prev_end,
        }
    }

    pub fn load_snapshot(&mut self, snapshot: Snapshot) {
        self.lexer.load_snapshot(snapshot.lexer);
        self.current = snapshot.current;
        self.pending = snapshot.pending;
        self.prev_end = snapshot.prev_end;
        #[cfg(debug_assertions)]
        {
            self.current_display = self.current.kind.to_string();
        }
    }

    /// Advances the stream to the next token, updating the current token.
    pub fn advance<F: From<TokenFault>>(
        &mut self,
        factory: &mut SharedStrFactory,
        faults: &mut Vec<F>,
    ) -> Result<(), F> {
        self.current = Self::next_token(
            &mut self.lexer,
            &mut self.pending,
            &mut self.prev_end,
            factory,
            faults,
        )?;

        #[cfg(debug_assertions)]
        {
            self.current_display = self.current.kind.to_string();
        }
        Ok(())
    }

    /// Peeks at the next token without advancing the stream position.
    pub fn peek<F: From<TokenFault>>(
        &mut self,
        factory: &mut SharedStrFactory,
        faults: &mut Vec<F>,
    ) -> Result<Token, F> {
        let mut lexer = self.lexer.clone();
        let mut pending = self.pending.clone();
        let mut prev_end = self.prev_end;
        Self::next_token(&mut lexer, &mut pending, &mut prev_end, factory, faults)
    }

    pub fn consume_advance<F: From<TokenFault>>(
        &mut self,
        factory: &mut SharedStrFactory,
        faults: &mut Vec<F>,
    ) -> (Token, Option<F>) {
        use std::mem::swap;

        let mut consume_token = Token::new(TokenKind::EndLine, Span::new_error());
        swap(&mut self.current, &mut consume_token);
        if let Err(err) = self.advance(factory, faults) {
            (consume_token, Some(err))
        } else {
            (consume_token, None)
        }
    }

    /// Returns a reference to the current token.
    pub fn current(&self) -> &Token {
        &self.current
    }

    pub fn to_list<F: From<TokenFault>>(
        &mut self,
        factory: &mut SharedStrFactory,
        faults: &mut Vec<F>,
    ) -> Result<Box<[Token]>, F> {
        let mut tokens = Vec::new();
        loop {
            let token = Self::next_token(
                &mut self.lexer,
                &mut self.pending,
                &mut self.prev_end,
                factory,
                faults,
            )?;
            if let TokenKind::EndFile = token.kind {
                return Ok(tokens.into());
            }

            tokens.push(token);
        }
    }

    /// Next token in legacy form: a token with `nl_before` is preceded by a synthesized `EndLine`.
    /// A lexical error is returned as an `Err` (the old behaviour).
    fn next_token<F: From<TokenFault>>(
        lexer: &mut Lexer<'src>,
        pending: &mut Option<Token>,
        prev_end: &mut Span,
        factory: &mut SharedStrFactory,
        faults: &mut Vec<F>,
    ) -> Result<Token, F> {
        if let Some(token) = pending.take() {
            *prev_end = token.span;
            return Ok(token);
        }

        // `faults` is shared with the caller, so only a fault added by this call counts as a lexical error
        let before = faults.len();
        let token = lexer.next(factory, faults);
        if faults.len() > before {
            if let Some(fault) = faults.pop() {
                return Err(fault);
            }
        }

        if token.nl_before {
            let mut end_line = Token::new(
                TokenKind::EndLine,
                Span {
                    path: token.span.path,
                    start: prev_end.end,
                    end: prev_end.end,
                },
            );
            end_line.nl_before = false;
            *pending = Some(Token {
                nl_before: false,
                ..token
            });
            return Ok(end_line);
        }

        *prev_end = token.span;
        Ok(token)
    }
}

#[cfg(test)]
mod stream_tests {
    use super::*;

    type TestResult<T = ()> = Result<T, TestFault>;

    #[derive(Debug)]
    #[allow(unused)]
    struct TestFault(TokenFault);
    impl From<TokenFault> for TestFault {
        fn from(value: TokenFault) -> Self {
            Self(value)
        }
    }

    struct TestTokenStream<'src> {
        inner: TokenStream<'src>,
        factory: SharedStrFactory,
        faults: Vec<TestFault>,
    }
    impl<'src> TestTokenStream<'src> {
        fn new(source: &'src [u8]) -> TestResult<Self> {
            let mut factory = SharedStrFactory::new();
            let mut faults = vec![];
            Ok(Self {
                inner: TokenStream::new(source, FileId::ERROR, &mut factory, &mut faults)?,
                factory,
                faults,
            })
        }

        fn current(&self) -> &Token {
            self.inner.current()
        }

        fn advance(&mut self) -> TestResult {
            self.inner.advance(&mut self.factory, &mut self.faults)
        }

        fn peek(&mut self) -> TestResult<Token> {
            self.inner.peek(&mut self.factory, &mut self.faults)
        }
    }

    /// Kinds of every token in the legacy stream, including the final `EndFile`.
    fn kinds(src: &str) -> Vec<String> {
        let mut stream = TestTokenStream::new(src.as_bytes()).unwrap();
        let mut out = vec![stream.current().kind.to_string()];
        while !matches!(stream.current().kind, TokenKind::EndFile) {
            stream.advance().unwrap();
            out.push(stream.current().kind.to_string());
        }
        out
    }

    fn is_end_line(s: &str) -> bool {
        s == TokenKind::EndLine.to_string()
    }

    #[test]
    fn newline_becomes_one_end_line_between_tokens() {
        let k = kinds("a\nb");
        assert_eq!(k.len(), 4, "{k:?}"); // a, EndLine, b, EndFile
        assert!(is_end_line(&k[1]), "{k:?}");
    }

    #[test]
    fn blank_lines_and_comments_collapse_to_one_end_line() {
        let k = kinds("a\n\n// c\n\nb");
        assert_eq!(k.iter().filter(|s| is_end_line(s)).count(), 1, "{k:?}");
    }

    #[test]
    fn trailing_newline_gives_end_line_then_end_file() {
        let k = kinds("a\n");
        assert_eq!(k.len(), 3, "{k:?}");
        assert!(is_end_line(&k[1]), "{k:?}");
    }

    #[test]
    fn no_newline_no_end_line() {
        let k = kinds("a b");
        assert!(k.iter().all(|s| !is_end_line(s)), "{k:?}");
    }

    #[test]
    fn peek_sees_the_synthesized_end_line_and_does_not_consume() {
        let mut stream = TestTokenStream::new(b"a\nb").unwrap();
        let peeked = stream.peek().unwrap();
        assert!(matches!(peeked.kind, TokenKind::EndLine));
        stream.advance().unwrap();
        assert!(matches!(stream.current().kind, TokenKind::EndLine));
    }

    #[test]
    fn snapshot_taken_on_end_line_restores_the_held_back_token() {
        let mut stream = TestTokenStream::new(b"a\nb").unwrap();
        stream.advance().unwrap(); // EndLine, `b` is held back
        let snapshot = stream.inner.save_snapshot();
        stream.advance().unwrap(); // b
        stream.advance().unwrap(); // EndFile
        stream.inner.load_snapshot(snapshot);
        assert!(matches!(stream.current().kind, TokenKind::EndLine));
        stream.advance().unwrap();
        assert!(matches!(stream.current().kind, TokenKind::Ident(_)));
    }

    #[test]
    fn existing_faults_in_the_shared_vec_are_not_mistaken_for_lexical_errors() {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<TestFault> = vec![];
        let mut stream =
            TokenStream::new(b"a b", FileId::ERROR, &mut factory, &mut faults).unwrap();

        // a fault from some other stage, already in the caller's vec
        let other = TokenStream::new(b"$", FileId::ERROR, &mut factory, &mut faults);
        assert!(other.is_err());
        faults.push(other.err().unwrap());

        assert!(stream.advance(&mut factory, &mut faults).is_ok());
        assert_eq!(faults.len(), 1);
    }

    #[test]
    fn lexical_error_is_returned_as_err_like_before() {
        let mut stream = TestTokenStream::new(b"a $").unwrap();
        assert!(stream.advance().is_err());
    }
}
