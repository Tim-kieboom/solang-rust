use crate::{
    error::{TokenFault, TokenResult},
    lexer::{Lexer, LexerSnapshot},
    token::{Token, TokenKind},
};
use utils::span::{FileId, Span};
pub mod error;
mod lexer;
pub mod token;

pub fn tokens<'src>(source: &'src [u8], file: FileId) -> TokenResult<TokenStream<'src>> {
    TokenStream::new(source, file)
}

pub struct Snapshot {
    lexer: LexerSnapshot,
    current: Token,
}

pub struct TokenStream<'src> {
    lexer: Lexer<'src>,
    current: Token,
}
impl<'src> TokenStream<'src> {
    pub fn new(source: &'src [u8], file: FileId) -> TokenResult<Self> {
        let mut this = Self {
            lexer: Lexer::new(source, file),
            current: Token::new(TokenKind::EndLine, Span::new_error()),
        };
        this.advance()?;
        Ok(this)
    }

    pub fn save_snapshot(&self) -> Snapshot {
        Snapshot {
            lexer: self.lexer.save_snapshot(),
            current: self.current.clone(),
        }
    }

    pub fn load_snapshot(&mut self, snapshot: Snapshot) {
        self.lexer.load_snapshot(snapshot.lexer);
        self.current = snapshot.current;
    }

    pub fn advance(&mut self) -> TokenResult {
        self.current = self.lexer.next()?;
        Ok(())
    }

    pub fn consume_advance(&mut self) -> (Token, Option<TokenFault>) {
        use std::mem::swap;

        let mut consume_token = Token::new(TokenKind::EndLine, Span::new_error());
        swap(&mut self.current, &mut consume_token);
        if let Err(err) = self.advance() {
            (consume_token, Some(err))
        } else {
            (consume_token, None)
        }
    }

    pub fn current(&self) -> &Token {
        &self.current
    }

    pub fn to_list(&mut self) -> TokenResult<Box<[Token]>> {
        let mut tokens = Vec::new();
        loop {
            let token = self.lexer.next()?;
            if let TokenKind::EndFile = token.kind {
                return Ok(tokens.into());
            }

            tokens.push(token);
        }
    }
}
