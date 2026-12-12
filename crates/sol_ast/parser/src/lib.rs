mod expression;
mod function;
mod parser;
mod statement;
mod types;
mod utils;

use crate::{parser::FileParser, statement::declare::create_assignment_tokens};
use ::utils::{collections::shared_str::SharedStrFactory, span::FileId};
use ast::PackageId;

pub fn parse(
    source: &[u8],
    file: FileId,
    root: PackageId,
    crate_id: ast::CrateId,
    context: &mut ast::GlobalContext,
    factory: &mut SharedStrFactory,
) -> ast::Result<ast::File> {
    context.root_crate_mut().root = root;
    let assignment_tokens = create_assignment_tokens();
    let parser = FileParser::new(crate_id, source, file, context, factory, &assignment_tokens)?;
    Ok(parser.parse_file(file))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod expression_tests;
