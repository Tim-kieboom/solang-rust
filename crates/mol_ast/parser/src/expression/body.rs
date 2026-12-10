use ast::{Body, BodyId};
use tokenizer::token::TokenKind;

use crate::{
    parser::FileParser,
    utils::{CURLY_CLOSE, CURLY_OPEN, SEMI_COLON},
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_body(&mut self) -> ast::Result<BodyId> {
        const END_TOKENS: &[TokenKind] = &[CURLY_CLOSE, TokenKind::EndFile];
        let start_span = self.token().span;

        let mut statements = vec![];
        self.expect(&CURLY_OPEN)?;
        while !self.current_is_any(END_TOKENS) {
            self.skip_end_lines();
            if self.current_is(&CURLY_CLOSE) {
                break;
            }

            match self.parse_statement_id() {
                Ok(val) => statements.push(val),
                Err(err) => {
                    self.log_fault(err);
                    self.skip_end_lines();
                }
            }

            self.skip_while_any(&[SEMI_COLON, TokenKind::EndLine]);
        }

        self.expect(&CURLY_CLOSE)?;

        let span = self.span_combine(start_span);
        Ok(self.krate_mut().bodies.alloc_new(|id| Body {
            id,
            span,
            statements: statements.into(),
        }))
    }
}
