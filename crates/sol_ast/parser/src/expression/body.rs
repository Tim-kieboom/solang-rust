use ast::{Body, BodyId};
use tokenizer::token::TokenKind;

use crate::{
    parser::FileParser,
    utils::{CURLY_CLOSE, CURLY_OPEN, SEMI_COLON},
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    /// Parses `{ statement* }`.
    ///
    /// A statement that fails to parse is logged as a fault and skipped, so one bad
    /// statement does not hide the rest of the body. The closing `}` is never
    /// consumed by that recovery.
    pub(crate) fn parse_body(&mut self) -> ast::Result<BodyId> {
        let start_span = self.token().span;
        self.expect(&CURLY_OPEN)?;

        let mut statements = vec![];
        loop {
            self.skip_while_any(&[TokenKind::EndLine, SEMI_COLON]);
            if self.current_is_any(&[CURLY_CLOSE, TokenKind::EndFile]) {
                break;
            }

            match self.parse_statement_id() {
                Ok(id) => statements.push(id),
                Err(err) => {
                    self.log_fault(err);
                    self.skip_over_body_statement();
                }
            }
        }

        let end_span = self.token().span;
        self.expect(&CURLY_CLOSE)?;

        let span = start_span.combine(end_span);
        let statements = statements.into();
        Ok(self.krate_mut().bodies.alloc_new(|id| Body {
            id,
            span,
            statements,
        }))
    }

    /// Error recovery inside a body: skips to the end of the statement (`;` or end of
    /// line outside nested braces) and stops in front of the body's closing `}`.
    fn skip_over_body_statement(&mut self) {
        let mut depth = 0usize;

        while !self.current_is(&TokenKind::EndFile) {
            match &self.token().kind {
                &CURLY_OPEN => depth += 1,
                &CURLY_CLOSE => {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                }
                &TokenKind::EndLine | &SEMI_COLON if depth == 0 => return,
                _ => (),
            }

            self.bump();
        }
    }
}
