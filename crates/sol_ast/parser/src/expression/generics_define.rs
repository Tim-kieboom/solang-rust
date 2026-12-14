use ast::{ResultTryErr, ResultTryNotValue, TryNotValue, TryOk, TypeNode};
use tokenizer::token::TokenKind;

use crate::{
    parser::FileParser,
    utils::{ARROW_LEFT, ARROW_RIGHT, ASSIGN, COMMA},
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
            // only `name = Type` entries make a generic list, anything else (`a < b`)
            // is a comparison and must fall back to the expression parser
            let is_named =
                matches!(self.token().kind, TokenKind::Ident(_)) && self.peek_is(&ASSIGN);
            if !is_named {
                return TryNotValue(self.get_expect_error(&ASSIGN));
            }

            self.bump();
            self.bump();
            types.push(self.try_parse_type()?);

            if self.current_is(&ARROW_RIGHT) {
                self.bump();
                return TryOk(types);
            }

            self.expect(&COMMA).try_not_value()?;
        }
    }
}
