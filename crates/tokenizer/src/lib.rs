use crate::{
    error::TokenResult,
    lexer::Lexer,
    token::{Token, TokenKind},
};
use utils::span::{FileId, Span};
pub mod declare_store;
pub mod error;
mod lexer;
pub mod token;

pub fn parse<'src>(source: &'src [u8], file: FileId) -> TokenResult<TokenStream<'src>> {
    TokenStream::new(source, file)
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

    pub fn advance(&mut self) -> TokenResult {
        let token = self.lexer.next()?;
        self.current = token;
        Ok(())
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
