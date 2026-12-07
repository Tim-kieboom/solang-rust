use ast::{AstResult, Statement, StatementId};
use tokenizer::token::TokenKind;

use crate::{
    FileParser,
    utils::{
        CURLY_CLOSE, CURLY_OPEN, HASH, SEMI_COLON, STAMENT_END_TOKENS, STAMENT_SKIP_TOKENS, STAR,
    },
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub fn parse_global_statements(&mut self) {
        self.skip_end_lines();

        while !self.current_is(&TokenKind::EndFile) {
            match self.parse_statement_id() {
                Ok(id) => self.items.push(id),
                Err(err) => {
                    self.log_fault(err);
                    self.skip_over_statement();
                }
            }

            if self.current_is(&SEMI_COLON) {
                self.bump();
            }
            self.skip_end_lines();
        }
    }

    pub fn parse_statement_id(&mut self) -> AstResult<StatementId> {
        let node = self.parse_statement()?;
        Ok(self.krate.statements.alloc(node))
    }

    pub fn parse_statement(&mut self) -> AstResult<Statement> {
        let snapshot = self.tokens.save_snapshot();

        self.skip_while_any(STAMENT_SKIP_TOKENS);
        let start_span = self.token().span;

        if self.current_is(&HASH) {
            todo!("attribute not yet implemented")
        }

        if self.current_is(&STAR) {
            todo!("deref or deref assign")
        }

        todo!()
    }

    fn skip_over_statement(&mut self) {
        let mut curly_bracket_stack = 0usize;

        while !self.current_is(&TokenKind::EndFile) {
            self.bump();

            if self.current_is(&CURLY_OPEN) {
                curly_bracket_stack = curly_bracket_stack.saturating_add(1)
            }

            if self.current_is(&CURLY_CLOSE) {
                curly_bracket_stack = curly_bracket_stack.saturating_sub(1)
            }

            if self.current_is_any(STAMENT_END_TOKENS) && curly_bracket_stack == 0 {
                if self.current_is(&CURLY_CLOSE) {
                    self.bump();
                }
                return;
            }
        }
    }
}
