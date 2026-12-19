mod error;
mod visualize;

use crate::error::{MolFault, MolResult};
use ast::GlobalContext;
use std::{path::PathBuf, sync::LazyLock};
use utils::{
    collections::shared_str::SharedStrFactory,
    fault::{DisplayErrorMode, Faultable},
};

const MOL_PROJECT_PATH: LazyLock<PathBuf> =
    LazyLock::new(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testMol")));

const ERROR_MODE: DisplayErrorMode = DisplayErrorMode::NONE
    // .add(DisplayErrorMode::WITH_BACKTRACE)
    .add(DisplayErrorMode::WITH_PREVIEW)
    .add(DisplayErrorMode::WITH_COLOR);

fn main() {
    let mut context = GlobalContext::new();
    if let Err(err) = run(&mut context) {
        let krate = context.root_crate_mut();
        eprintln!("{}", err.to_display(&krate.files, ERROR_MODE))
    }
}

fn run(context: &mut GlobalContext) -> MolResult {
    let mut factory = SharedStrFactory::new();

    // canonical, so the `// file` headers do not show `crates/tester/../../testMol`
    let project = MOL_PROJECT_PATH
        .canonicalize()
        .unwrap_or_else(|_| MOL_PROJECT_PATH.clone());

    // the whole crate: `src/` and, in test mode, `tests/`
    let parsed = compiler::parse_crate(
        project.as_path(),
        compiler::Mode::Test,
        context,
        &mut factory,
    );

    let krate = context.root_crate_mut();
    visualize::tokens(&parsed, &mut factory, krate)?;
    visualize::ast(&parsed, context)?;

    let krate = context.root_crate_mut();
    for fault in &krate.faults {
        eprintln!(
            "{}",
            MolFault::from(fault.clone()).to_display(&krate.files, ERROR_MODE)
        );
    }

    println!(
        "{} files parsed, {} faults",
        parsed.files.len(),
        krate.faults.len()
    );
    Ok(())
}
