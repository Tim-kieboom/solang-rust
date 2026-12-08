mod error;

use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

use ast::GlobalContext;
use utils::collections::shared_str::SharedStrFactory;

use crate::error::MolResult;

const SOURCE: &[u8] = include_bytes!("../../../testMol/main.sol");
const PATH: LazyLock<PathBuf> = LazyLock::new(|| {
    let mut this_folder = Path::new(file!()).parent().unwrap().to_path_buf();
    this_folder.push("../../../testMol/main.sol");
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

    let file_id = krate.insert_file(&*PATH)?;
    let mut factory = SharedStrFactory::new();

    let mut tokens = tokenizer::tokens(source, file_id, &mut factory)?;
    for token in tokens.to_list(&mut factory)? {
        println!("{:<10} {}", token.span.to_string(), token.kind);
    }

    let ast = parser::parse(
        source,
        file_id,
        krate.root,
        context.root(),
        context,
        &mut factory,
    )?;

    println!("{ast:#?}");
    Ok(())
}
