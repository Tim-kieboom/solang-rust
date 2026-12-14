use ast::{TryNotValue, TryOk, TypeNode};
use tokenizer::token::TokenKind;
use utils::fault::Faultable;

use crate::parser::FileParser;

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn try_parse_type(&mut self) -> ast::TryResult<TypeNode> {
        let ty = match &self.token().kind {
            TokenKind::Ident(ident) => TypeNode::Custom(ident.str.clone()),
            TokenKind::InternalType(types) => TypeNode::Internal(*types),
            _ => {
                return TryNotValue(ast::Fault::new_error(
                    ast::FaultKind::ExpectedType,
                    self.token().span,
                ));
            }
        };

        self.bump();
        TryOk(ty)
    }
}
