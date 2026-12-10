use ast::{TypeNode, TypeNodeId};

use crate::parser::FileParser;

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn try_parse_type(&mut self) -> ast::TryResult<TypeNode> {
        todo!()
    }
}
