use utils::{collections::shared_str::SharedStrFactory, span::FileId};

use crate::{
    error::{ParseError, TokenFault, TokenFaultKind},
    lexer::Lexer,
    token::{DocKind, Literal, Token, TokenKind},
};

struct TestLexer<'src> {
    factory: SharedStrFactory,
    faults: Vec<TokenFault>,
    lexer: Lexer<'src>,
}
impl<'src> TestLexer<'src> {
    fn new(source: &'src [u8]) -> Self {
        Self {
            factory: SharedStrFactory::new(),
            faults: vec![],
            lexer: Lexer::new(source, FileId::ERROR),
        }
    }

    fn next(&mut self) -> Token {
        self.lexer.next(&mut self.factory, &mut self.faults)
    }
}

/// Compact, comparable view of a token.
#[derive(Debug, PartialEq)]
enum T {
    Symbol(&'static str),
    Keyword(&'static str),
    InternalType(&'static str),
    Ident(String),
    Int(i64),
    Uint(u128),
    Float(f64),
    Char(char),
    Str(String),
    Suffixed(String),
    Lifetime(String),
    Doc(DocKind, String),
}

fn id(name: &str) -> T {
    T::Ident(name.to_string())
}

fn str_lit(value: &str) -> T {
    T::Str(value.to_string())
}

fn simplify(kind: &TokenKind) -> T {
    match kind {
        TokenKind::Symbol(s) => T::Symbol(s.as_str()),
        TokenKind::Keyword(k) => T::Keyword(k.as_str()),
        TokenKind::InternalType(ty) => T::InternalType(ty.as_str()),
        TokenKind::Ident(i) => T::Ident(i.str.to_string()),
        TokenKind::Literal(Literal::Int(v)) => T::Int(*v),
        TokenKind::Literal(Literal::Uint(v)) => T::Uint(*v),
        TokenKind::Literal(Literal::Float(v)) => T::Float(*v),
        TokenKind::Literal(Literal::Char(v)) => T::Char(*v),
        TokenKind::Literal(literal @ Literal::Suffixed(_)) => T::Suffixed(literal.to_string()),
        TokenKind::Literal(Literal::String(s)) => T::Str(s.str.to_string()),
        TokenKind::Lifetime(name) => T::Lifetime(name.as_str().to_string()),
        TokenKind::DocComment(doc) => T::Doc(doc.kind, doc.text.to_string()),
        other => panic!("unexpected token kind in test: {other:?}"),
    }
}

/// Lex everything, returning each token (up to, excluding, EndFile) with its `nl_before` flag,
/// or the first lexical error.
fn try_lex_flags(src: &str) -> Result<Vec<(T, bool)>, TokenFaultKind> {
    let mut lexer = TestLexer::new(src.as_bytes());
    let mut out = Vec::new();
    // guard against infinite loops in a broken lexer
    for _ in 0..10_000 {
        let token = lexer.next();
        if let Some(fault) = lexer.faults.pop() {
            return Err(fault.kind);
        }

        match token.kind {
            TokenKind::EndFile => return Ok(out),
            ref kind => out.push((simplify(kind), token.nl_before)),
        }
    }
    panic!("lexer did not terminate for {src:?}");
}

/// Lex everything, returning tokens up to (excluding) EndFile, or the first error.
fn try_lex(src: &str) -> Result<Vec<T>, TokenFaultKind> {
    Ok(try_lex_flags(src)?.into_iter().map(|(t, _)| t).collect())
}

fn lex(src: &str) -> Vec<T> {
    match try_lex(src) {
        Ok(tokens) => tokens,
        Err(err) => panic!("lexing {src:?} failed: {err}"),
    }
}

/// Which tokens of `src` have a newline before them (by token index).
fn nl_flags(src: &str) -> Vec<bool> {
    try_lex_flags(src)
        .unwrap_or_else(|err| panic!("lexing {src:?} failed: {err}"))
        .into_iter()
        .map(|(_, nl)| nl)
        .collect()
}

/// The line of the last identifier of `src`, as the lexer counted it (faults are ignored).
fn line_of_last_ident(src: &str) -> usize {
    let mut lexer = TestLexer::new(src.as_bytes());
    let mut line = 0;
    for _ in 0..10_000 {
        let token = lexer.next();
        match token.kind {
            TokenKind::EndFile => return line,
            TokenKind::Ident(_) => line = token.span.start.line,
            _ => {}
        }
    }
    panic!("lexer did not terminate for {src:?}");
}

/// Every fault of `src`, in the order they were reported.
fn lex_faults(src: &str) -> Vec<crate::error::TokenFault> {
    let mut lexer = TestLexer::new(src.as_bytes());
    for _ in 0..10_000 {
        if matches!(lexer.next().kind, TokenKind::EndFile) {
            return lexer.faults;
        }
    }
    panic!("lexer did not terminate for {src:?}");
}

fn lex_err(src: &str) -> TokenFaultKind {
    match try_lex(src) {
        Ok(tokens) => panic!("expected error for {src:?}, got {tokens:?}"),
        Err(err) => err,
    }
}

fn parse_error(src: &str) -> ParseError {
    match lex_err(src) {
        TokenFaultKind::ParseNumber(err) => err,
        other => panic!("{src}: {other}"),
    }
}

fn first_literal(src: &str) -> crate::token::Literal {
    use crate::token::TokenKind;
    let mut lexer = TestLexer::new(src.as_bytes());
    match lexer.next().kind {
        TokenKind::Literal(literal) => literal,
        other => panic!("{src}: {other:?}"),
    }
}

/// Lexes `src` completely and returns every fault with its mode.
fn all_faults(src: &[u8]) -> Vec<(TokenFaultKind, faults::FaultMode)> {
    let mut lexer = TestLexer::new(src);
    for _ in 0..1000 {
        if matches!(lexer.next().kind, crate::token::TokenKind::EndFile) {
            break;
        }
    }

    lexer
        .faults
        .into_iter()
        .map(|fault| (fault.kind, fault.mode))
        .collect()
}

/// Lexes `source` on its own thread: a lexer that never advances would hang the test run, not fail it.
fn finishes(source: &'static [u8]) -> bool {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = all_faults(source);
        let _ = sender.send(());
    });
    receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .is_ok()
}

mod comments;
mod numbers;
mod strings;
mod symbols;
mod tokens;
