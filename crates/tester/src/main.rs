mod error;
mod visualize;

use crate::error::MolResult;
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

    let mut faults = compiler::compile_faults(&parsed, context);
    let (def_map, collect_faults) = compiler::collect_parsed(&parsed, context, "testMol");
    faults.extend(collect_faults.into_iter().map(compiler::CompileFault::from));

    // slice 1 has no `std` yet: the crate is the only one the imports can reach
    let mut crates = compiler::Crates::new();
    if crates.add(def_map.clone()).is_ok() {
        faults.extend(compiler::check_imports(&crates, context.root()));
        faults.extend(compiler::attach_members(&crates, context.root()));
    }

    let krate = context.root_crate();
    for fault in &faults {
        eprintln!("{}", fault.display(&krate.files, ERROR_MODE));
    }

    visualize::tokens(&parsed, &mut factory, context.root_crate_mut())?;
    visualize::ast(&parsed, context)?;
    visualize::collect(&def_map, context.root_crate())?;
    visualize::resolve(&crates, context.root(), context.root_crate())?;

    println!(
        "{} files parsed, {} definitions collected, {} faults",
        parsed.files.len(),
        def_map.definitions().len(),
        faults.len()
    );
    Ok(())
}
