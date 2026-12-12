mod error;
mod visualize;

use crate::error::{MolFault, MolResult};
use ast::GlobalContext;
use std::{path::PathBuf, sync::LazyLock};
use utils::{
    collections::shared_str::SharedStrFactory,
    fault::{DisplayErrorMode, Faultable},
};

const SOURCE: &[u8] = include_bytes!("../../../testMol/src/main.sol");
const MOL_PROJECT_PATH: LazyLock<PathBuf> =
    LazyLock::new(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testMol")));

const ERROR_MODE: DisplayErrorMode =
    DisplayErrorMode::WITH_PREVIEW.add(DisplayErrorMode::WITH_COLOR);

fn main() {
    let mut context = GlobalContext::new();
    if let Err(err) = run(SOURCE, &mut context) {
        let krate = context.root_crate_mut();
        eprintln!("{}", err.to_display(&krate.files, ERROR_MODE))
    }
}

fn run(source: &[u8], context: &mut GlobalContext) -> MolResult {
    let krate = context.root_crate_mut();

    let main_path = MOL_PROJECT_PATH.as_path().join("src/main.sol");
    let file_id = krate.insert_file(&main_path)?;
    let mut factory = SharedStrFactory::new();

    let ast = parser::parse(
        source,
        file_id,
        krate.root,
        context.root(),
        context,
        &mut factory,
    )?;

    let krate = context.root_crate_mut();
    visualize::tokens(source, file_id, &mut factory, krate)?;
    visualize::ast(ast, context)?;

    let krate = context.root_crate_mut();
    for fault in &krate.faults {
        eprintln!(
            "{}",
            MolFault::from(fault.clone()).to_display(&krate.files, ERROR_MODE)
        );
    }
    Ok(())
}
