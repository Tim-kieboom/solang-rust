use ast::{Expression, For, If, Match};

use crate::parser::FileParser;

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_if(&mut self) -> ast::Result<Expression> {
        todo!()
    }

    pub(super) fn parse_for(&mut self) -> ast::Result<Expression> {
        todo!()
    }

    pub(super) fn parse_match(&mut self) -> ast::Result<Expression> {
        todo!()
    }
}
