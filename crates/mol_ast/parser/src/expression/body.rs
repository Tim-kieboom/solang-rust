use ast::{BodyId, TypeModifier};

use crate::parser::FileParser;

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_body(&mut self, modifier: Option<TypeModifier>) -> ast::Result<BodyId> {
        todo!()
    }
}
