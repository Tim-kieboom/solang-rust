mod statement;

use ::utils::span::FileId;
use ast::{AstFault, AstResult, File};
use tokenizer::{
    TokenStream,
    token::{Token, TokenKind},
};
mod utils;

pub fn parse(source: &[u8], file: FileId, krate: &mut ast::Crate) -> AstResult<ast::File> {
    let parser = FileParser::new(source, file, krate)?;
    Ok(parser.parse_file(file))
}

pub struct FileParser<'ctx, 'src> {
    tokens: TokenStream<'src>,
    krate: &'ctx mut ast::Crate,
    imports: Vec<ast::Import>,
    items: Vec<ast::StatementId>,
}
impl<'ctx, 'src> FileParser<'ctx, 'src> {
    fn new(source: &'src [u8], file: FileId, krate: &'ctx mut ast::Crate) -> AstResult<Self> {
        Ok(Self {
            krate,
            tokens: tokenizer::tokens(source, file)?,
            items: vec![],
            imports: vec![],
        })
    }

    fn parse_file(mut self, id: FileId) -> ast::File {
        self.parse_global_statements();
        File {
            id,
            items: self.items.into(),
            imports: self.imports.into(),
        }
    }

    /// Skips all [`TokenKind::EndLine`] tokens.
    fn skip_end_lines(&mut self) {
        self.skip_while_any(&[TokenKind::EndLine])
    }

    /// Skips tokens matching any of given kinds.
    fn skip_while_any(&mut self, kinds: &[TokenKind]) {
        while self.current_is_any(kinds) && !self.current_is(&TokenKind::EndFile) {
            self.bump();
        }
    }

    /// Checks if current token matches any of given kinds.
    fn current_is_any(&self, kinds: &[TokenKind]) -> bool {
        kinds.contains(&self.token().kind)
    }

    /// Checks if current token matches exact kind.
    fn current_is(&self, kind: &TokenKind) -> bool {
        &self.token().kind == kind
    }

    /// Returns reference to current token.
    fn token(&self) -> &Token {
        self.tokens.current()
    }

    /// Advances to next token.
    fn bump(&mut self) {
        if let Err(err) = self.tokens.advance() {
            self.log_fault(err);
        }
    }

    /// Consumes current token and advances.
    fn bump_consume(&mut self) -> Token {
        let token = match self.tokens.consume_advance() {
            (token, None) => token,
            (token, Some(err)) => {
                self.log_fault(err);
                token
            }
        };

        token
    }

    fn log_fault(&mut self, fault: impl Into<AstFault>) {
        self.krate.faults.push(fault.into());
    }
}
