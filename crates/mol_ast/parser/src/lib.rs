use tokenizer::{TokenStream, token::Token};

use crate::error::{ParseError, ParseResult};

pub mod error;

pub fn parse() {}

pub struct Parser<'crt, 'src> {
    tokens: TokenStream<'src>,
    krate: &'crt mut ast::Crate,
}
impl<'crt, 'src> Parser<'crt, 'src> {
    fn current(&self) -> &Token {
        self.tokens.current()
    }

    fn advance(&mut self) -> ParseResult {
        self.tokens.advance().map_err(ParseError::from)
    }
}
