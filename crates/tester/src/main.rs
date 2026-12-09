mod error;
mod visualize;

use crate::error::MolResult;
use ast::GlobalContext;
use std::{path::PathBuf, sync::LazyLock};
use utils::collections::shared_str::SharedStrFactory;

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

    visualize::ast(ast, context)?;
    visualize::tokens(source, file_id, &mut factory)?;
    Ok(())
}
