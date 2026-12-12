use ast::{ResultTryErr, ResultTryNotValue, TryOk, TypeNode};
use tokenizer::token::TokenKind;

use crate::{
    parser::FileParser,
    utils::{ARROW_LEFT, ASSIGN, COMMA},
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(crate) fn parse_generic_define(&mut self) -> ast::TryResult<Vec<TypeNode>> {
        let snapshot = self.tokens.save_snapshot();
        let result = self.inner_generic_define();
        if result.is_err() {
            self.tokens.load_snapshot(snapshot);
        }

        result
    }
    fn inner_generic_define(&mut self) -> ast::TryResult<Vec<TypeNode>> {
        self.expect(&ARROW_LEFT).try_err()?;
        let mut types = vec![];
        loop {
            if let TokenKind::Ident(_) = self.token().kind
                && self.peek_is(&ASSIGN)
            {
                self.bump();
                self.bump();
                let value = self.try_parse_type()?;

                types.push(value);
                if self.current_is(&ARROW_LEFT) {
                    self.bump();
                    break TryOk(types);
                }

                self.expect(&COMMA).try_not_value()?;
            }
        }
    }
}
