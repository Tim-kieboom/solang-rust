use ast::GlobalContext;
use utils::{collections::shared_str::SharedStrFactory, fault::Faultable, span::FileId};

use crate::{
    MOL_PROJECT_PATH,
    error::{MolFault, MolResult},
};

const AST_OUTPUT: &str = "output/visualize/ast.solc";
const TOKENS_OUTPUT: &str = "output/visualize/tokens.solc";

pub fn ast(ast: ast::File, context: &GlobalContext) -> MolResult {
    let code = ast::visualize::file_to_code(context.root_crate(), &ast);
    write_output(AST_OUTPUT, &code)?;
    println!("ast as code written to {AST_OUTPUT}");
    Ok(())
}

pub fn tokens(
    source: &[u8],
    file_id: FileId,
    factory: &mut SharedStrFactory,
    krate: &ast::Crate,
) -> MolResult {
    let mut tokens = tokenizer::tokens(source, file_id, factory)?;
    let mut token_dump = "".to_string();

    let list = tokens.to_list(factory)?;
    let mut tokens = list.iter();
    let Some(token) = tokens.next() else {
        write_output(TOKENS_OUTPUT, &token_dump)?;
        println!("tokens written to {TOKENS_OUTPUT}");
        return Ok(());
    };

    token_dump.push_str(&format!(
        "{:<10} {}\n",
        token.span.display_with_span(&krate.files),
        token.kind
    ));

    for token in tokens {
        token_dump.push_str(&format!("{:<10} {}\n", token.span, token.kind));
    }
    write_output(TOKENS_OUTPUT, &token_dump)?;
    println!("tokens written to {TOKENS_OUTPUT}");
    Ok(())
}

fn write_output(path: &str, content: &str) -> MolResult {
    let mut pathbuf = MOL_PROJECT_PATH.clone();
    pathbuf.push(path);
    if let Some(folder) = pathbuf.parent() {
        if let Err(err) = std::fs::create_dir_all(folder) {
            return Err(MolFault::new_empty_span(
                ast::PathError::new(err, pathbuf).into(),
            ));
        }
    }
    std::fs::write(&pathbuf, content)
        .map_err(|err| MolFault::new_empty_span(ast::PathError::new(err, pathbuf).into()))
}
