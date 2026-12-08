use ast::{Expression, ExpressionId};
use tokenizer::token::TokenKind;

use crate::parser::FileParser;

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_expression_id(
        &mut self,
        end_tokens: &[TokenKind],
    ) -> ast::Result<ExpressionId> {
        let node = self.parse_expression(end_tokens)?;
        let id = self.alloc_expression(node);
        Ok(id)
    }

    pub(super) fn parse_expression(
        &mut self,
        _end_tokens: &[TokenKind],
    ) -> ast::Result<Expression> {
        todo!("parse_expression")
    }
}
