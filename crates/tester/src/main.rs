mod error;

use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

use ast::GlobalContext;
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

use crate::error::{MolError, MolResult};

const MOL_PROJECT_PATH: LazyLock<PathBuf> =
    LazyLock::new(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testMol")));

const SOURCE: &[u8] = include_bytes!("../../../testMol/src/main.sol");
const MAIN_PATH: LazyLock<PathBuf> = LazyLock::new(|| {
    let mut this_folder = MOL_PROJECT_PATH.clone();
    this_folder.push("src/main.sol");
    this_folder
});

fn main() {
    let mut context = GlobalContext::new();
    if let Err(err) = run(SOURCE, &mut context) {
        let krate = context.root_crate_mut();
        eprintln!("{}", err.to_display(&krate.files))
    }
}

fn run(source: &[u8], context: &mut GlobalContext) -> MolResult {
    let krate = context.root_crate_mut();

    let file_id = krate.insert_file(&*MAIN_PATH)?;
    let mut factory = SharedStrFactory::new();

    let ast = parser::parse(
        source,
        file_id,
        krate.root,
        context.root(),
        context,
        &mut factory,
    )?;

    write_tokens(source, file_id, &mut factory)?;
    write_ast(ast, context)?;
    Ok(())
}
/// Generated files go under `testMol/output/`, relative to this crate so any cwd works.
const AST_OUTPUT: &str = "output/visualize/ast.solc";
const TOKENS_OUTPUT: &str = "output/visualize/tokens.solc";

fn write_tokens(source: &[u8], file_id: FileId, factory: &mut SharedStrFactory) -> MolResult {
    let mut tokens = tokenizer::tokens(source, file_id, factory)?;
    let mut token_dump = String::new();
    for token in tokens.to_list(factory)? {
        token_dump.push_str(&format!("{:<10} {}\n", token.span.to_string(), token.kind));
    }
    write_output(TOKENS_OUTPUT, &token_dump)?;
    println!("tokens written to {TOKENS_OUTPUT}");
    Ok(())
}

fn write_ast(ast: ast::File, context: &GlobalContext) -> MolResult {
    let code = ast::visualize::file_to_code(context.root_crate(), &ast);
    write_output(AST_OUTPUT, &code)?;
    println!("ast as code written to {AST_OUTPUT}");
    Ok(())
}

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
