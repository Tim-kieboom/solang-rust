mod error;
mod visualize;

use crate::error::MolResult;
use compiler::Compiler;
use std::{path::PathBuf, sync::LazyLock};
use utils::fault::{DisplayErrorMode, Faultable};

const COMPILER_MODE: compiler::Mode = compiler::Mode::Test;
const MOL_PROJECT_PATH: LazyLock<PathBuf> =
    LazyLock::new(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testMol")));

const ERROR_MODE: DisplayErrorMode = DisplayErrorMode::NONE
    // .add(DisplayErrorMode::WITH_BACKTRACE)
    .add(DisplayErrorMode::WITH_PREVIEW)
    .add(DisplayErrorMode::WITH_COLOR);

fn main() {
    let mut compiler = Compiler::new(COMPILER_MODE);
    if let Err(err) = run(&mut compiler) {
        let krate = compiler.ast_context().root_crate();
        eprintln!("{}", err.to_display(&krate.files, ERROR_MODE))
    }
}

fn run(compiler: &mut Compiler) -> MolResult {
    // canonical, so the `// file` headers do not show `crates/tester/../../testMol`
    let project = MOL_PROJECT_PATH
        .canonicalize()
        .unwrap_or_else(|_| MOL_PROJECT_PATH.clone());

    let parsed = compiler.parse(project);
    let def_map = compiler.collect(&parsed, "testMol");
    let root = compiler.ast_context().root();
    let _attached = compiler.resolve(def_map.clone(), root)?;

    let krate = compiler.ast_context().root_crate();
    for fault in compiler.faults() {
        eprintln!("{}", fault.display(&krate.files, ERROR_MODE));
    }

    visualize::tokens(&parsed, compiler.shared_str_factory_mut())?;

    let context = compiler.ast_context();
    visualize::ast(&parsed, context)?;
    visualize::collect(&def_map, context.root_crate())?;
    visualize::resolve(compiler.crates(), context.root(), context.root_crate())?;

    println!(
        "{} files parsed, {} definitions collected, {} faults",
        parsed.files.len(),
        def_map.definitions().len(),
        compiler.faults().len()
    );
    Ok(())
}
