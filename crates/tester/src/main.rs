// `Fault` carries a span, a kind and a debug backtrace: boxing it would touch every `?` of the parser, and the error path is cold.
#![allow(clippy::result_large_err)]
mod error;
mod visualize;

use crate::error::MolResult;
use compiler::Compiler;
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};
use utils::fault::{DisplayErrorMode, Faultable};

const COMPILER_MODE: compiler::Mode = compiler::Mode::Test;
static MOL_PROJECT_PATH: LazyLock<PathBuf> =
    LazyLock::new(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testMol")));

/// The package of `testMol/` to compile when none is named on the command line.
const DEFAULT_PACKAGE: &str = "sol";

const ERROR_MODE: DisplayErrorMode = DisplayErrorMode::NONE
    // .add(DisplayErrorMode::WITH_BACKTRACE)
    .add(DisplayErrorMode::WITH_PREVIEW)
    .add(DisplayErrorMode::WITH_COLOR);

/// The same display as the terminal, without colour.
const LOG_MODE: DisplayErrorMode = DisplayErrorMode::NONE.add(DisplayErrorMode::WITH_PREVIEW);

fn main() {
    let package = std::env::args()
        .nth(1)
        .unwrap_or_else(|| DEFAULT_PACKAGE.to_string());

    let mut compiler = Compiler::new(COMPILER_MODE);
    if let Err(err) = run(&mut compiler, &package) {
        let krate = compiler.ast_context().root_crate();
        eprintln!("{}", err.to_display(&krate.files, ERROR_MODE))
    }
}

fn run(compiler: &mut Compiler, package: &str) -> MolResult {
    // canonical, so the `// file` headers do not show `crates/tester/../../testMol`
    let folder = MOL_PROJECT_PATH.join(package);
    let project = folder.canonicalize().unwrap_or(folder);

    // the printouts and `faults.log` live in the package, in `<package>/output`
    let out = project.join("output");
    compiler.load_standard()?;
    let parsed = compiler.parse(project);
    let def_map = compiler.collect(&parsed, package);
    let root = compiler.ast_context().root();
    let resolved = compiler.resolve(def_map.clone(), root);

    let krate = compiler.ast_context().root_crate();
    for fault in compiler.faults() {
        eprintln!("{}", fault.display(&krate.files, ERROR_MODE));
    }
    write_fault_log(&out, compiler, &krate.files)?;
    let _attached = resolved?;

    visualize::tokens(&out, &parsed, compiler.shared_str_factory_mut())?;

    let context = compiler.ast_context();
    visualize::ast(&out, &parsed, context)?;
    visualize::collect(&out, &def_map, context.root_crate())?;
    visualize::resolve(
        &out,
        compiler.crates(),
        context.root(),
        context.root_crate(),
    )?;

    println!(
        "{} files parsed, {} definitions collected, {} faults",
        parsed.files.len(),
        def_map.definitions().len(),
        compiler.faults().len()
    );
    Ok(())
}

/// `output/faults.log`: every fault of the run, without colour. The file exists only when there are faults;
/// a clean run removes the one an earlier run left.
fn write_fault_log(
    out: &Path,
    compiler: &Compiler,
    files: &utils::collections::id_arena::IdArena<utils::span::FileId, std::sync::Arc<Path>>,
) -> MolResult {
    let log = out.join("faults.log");
    if compiler.faults().is_empty() {
        let _ = std::fs::remove_file(&log);
        return Ok(());
    }

    let text: Vec<String> = compiler
        .faults()
        .iter()
        .map(|fault| fault.display(files, LOG_MODE).to_string())
        .collect();
    visualize::write_output(out, "faults.log", &text.join("\n\n"))
}
