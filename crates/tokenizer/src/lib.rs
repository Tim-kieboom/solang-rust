use crate::{
    error::{TokenFault, TokenResult},
    lexer::{Lexer, LexerSnapshot},
    token::{Token, TokenKind},
};
use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, Span},
};
pub mod error;
mod lexer;
pub mod token;

pub fn tokens<'src>(
    source: &'src [u8],
    file: FileId,
    factory: &mut SharedStrFactory,
) -> TokenResult<TokenStream<'src>> {
    TokenStream::new(source, file, factory)
}

pub struct Snapshot {
    lexer: LexerSnapshot,
    current: Token,
}

#[derive(Debug, Clone)]
pub struct TokenStream<'src> {
    lexer: Lexer<'src>,
    current: Token,
    #[cfg(debug_assertions)]
    current_display: String,
}
impl<'src> TokenStream<'src> {
    pub fn new(
        source: &'src [u8],
        file: FileId,
        factory: &mut SharedStrFactory,
    ) -> TokenResult<Self> {
        let mut this = Self {
            lexer: Lexer::new(source, file),
            current: Token::new(TokenKind::EndLine, Span::new_error()),
            #[cfg(debug_assertions)]
            current_display: String::new(),
        };
        this.advance(factory)?;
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
        #[cfg(debug_assertions)]
        {
            self.current_display = self.current.kind.to_string();
        }
    }

    /// Advances the stream to the next token, updating the current token.
    pub fn advance(&mut self, factory: &mut SharedStrFactory) -> TokenResult {
        self.current = self.lexer.next(factory)?;

        #[cfg(debug_assertions)]
        {
            self.current_display = self.current.kind.to_string();
        }
        Ok(())
    }

    /// Peeks at the next token without advancing the stream position.
    pub fn peek(&mut self, factory: &mut SharedStrFactory) -> Result<Token, TokenFault> {
        self.lexer.clone().next(factory)
    }

    pub fn consume_advance(
        &mut self,
        factory: &mut SharedStrFactory,
    ) -> (Token, Option<TokenFault>) {
        use std::mem::swap;

        let mut consume_token = Token::new(TokenKind::EndLine, Span::new_error());
        swap(&mut self.current, &mut consume_token);
        if let Err(err) = self.advance(factory) {
            (consume_token, Some(err))
        } else {
            (consume_token, None)
        }
    }

    /// Returns a reference to the current token.
    pub fn current(&self) -> &Token {
        &self.current
    }

    pub fn to_list(&mut self, factory: &mut SharedStrFactory) -> TokenResult<Box<[Token]>> {
        let mut tokens = Vec::new();
        loop {
            let token = self.lexer.next(factory)?;
            if let TokenKind::EndFile = token.kind {
                return Ok(tokens.into());
            }

            tokens.push(token);
        }
    }
}
