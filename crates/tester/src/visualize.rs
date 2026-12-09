use ast::GlobalContext;
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

use crate::{
    MOL_PROJECT_PATH,
    error::{MolError, MolResult},
};

pub fn ast(ast: ast::File, context: &GlobalContext) -> MolResult {
    let code = ast::visualize::file_to_code(context.root_crate(), &ast);
    write_output(AST_OUTPUT, &code)?;
    println!("ast as code written to {AST_OUTPUT}");
    Ok(())
}

pub fn tokens(source: &[u8], file_id: FileId, factory: &mut SharedStrFactory) -> MolResult {
    let mut tokens = tokenizer::tokens(source, file_id, factory)?;
    let mut token_dump = String::new();
    for token in tokens.to_list(factory)? {
        token_dump.push_str(&format!("{:<10} {}\n", token.span.to_string(), token.kind));
    }
    write_output(TOKENS_OUTPUT, &token_dump)?;
    println!("tokens written to {TOKENS_OUTPUT}");
    Ok(())
}

/// Generated files go under `testMol/output/`, relative to this crate so any cwd works.
const AST_OUTPUT: &str = "output/visualize/ast.solc";
const TOKENS_OUTPUT: &str = "output/visualize/tokens.solc";

fn write_output(path: &str, content: &str) -> MolResult {
    let mut pathbuf = MOL_PROJECT_PATH.clone();
    pathbuf.push(path);
    if let Some(folder) = pathbuf.parent() {
        if let Err(err) = std::fs::create_dir_all(folder) {
            return Err(MolError::new_empty_span(
                ast::PathError::new(err, pathbuf).into(),
            ));
        }
    }
    std::fs::write(&pathbuf, content)
        .map_err(|err| MolError::new_empty_span(ast::PathError::new(err, pathbuf).into()))
}
