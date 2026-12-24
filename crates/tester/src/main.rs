// `Fault` carries a span, a kind and a debug backtrace: boxing it would touch every `?` of the parser, and the error path is cold.
#![allow(clippy::result_large_err)]
mod error;
mod visualize;

use crate::error::CompileResult;
use compiler::Compiler;
use faults::DisplayErrorMode;
use std::process::ExitCode;
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};
use utils::collections::shared_str::SharedStrFactory;

const COMPILER_MODE: compiler::Mode = compiler::Mode::Test;
static TEST_PROJECTS_PATH: LazyLock<PathBuf> =
    LazyLock::new(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testMol")));

/// The package of `testMol/` to compile when none is named on the command line.
const DEFAULT_PACKAGE: &str = "sol";

const ERROR_MODE: DisplayErrorMode = DisplayErrorMode::NONE
    // .add(DisplayErrorMode::WITH_BACKTRACE)
    .add(DisplayErrorMode::WITH_PREVIEW)
    .add(DisplayErrorMode::WITH_COLOR);

/// The same display as the terminal, without colour.
const LOG_MODE: DisplayErrorMode = DisplayErrorMode::NONE.add(DisplayErrorMode::WITH_PREVIEW);

fn main() -> ExitCode {
    let package = std::env::args()
        .nth(1)
        .unwrap_or_else(|| DEFAULT_PACKAGE.to_string());

    let mut compiler = Compiler::new(COMPILER_MODE);
    let result = run(&mut compiler, &package);
    if let Err(err) = &result {
        let sources = compiler.ast_context().sources();
        eprintln!("{}", err.display(sources, ERROR_MODE))
    }

    // scripts and CI read the exit status
    if result.is_err() || !compiler.faults().is_empty() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run(compiler: &mut Compiler, package: &str) -> CompileResult {
    // canonical, so the `// file` headers do not show `crates/tester/../../testMol`
    let folder = TEST_PROJECTS_PATH.join(package);
    let project = folder.canonicalize().unwrap_or(folder);

    // the printouts and `faults.log` live in the package, in `<package>/output`
    let out = project.join("output");
    compiler.load_standard()?;
    let compiled = compiler.compile_crate(package, project);

    let sources = compiler.ast_context().sources();
    for fault in compiler.faults() {
        eprintln!("{}", fault.display(sources, ERROR_MODE));
    }
    write_fault_log(&out, compiler, sources)?;
    let root = compiled?;
    let Some(data) = compiler.crate_data(root) else {
        return Ok(());
    };
    let parsed = data.parsed();

    // one printout that cannot be written does not stop the others: each failure is shown, the first one is returned
    let tokens = visualize::tokens(&out, parsed, &mut SharedStrFactory::new());
    let context = compiler.ast_context();
    let def_map = compiler.crates().get(root);
    let data = compiler.crate_datas().get(root);
    let results = [
        tokens,
        visualize::ast(&out, parsed, context),
        match def_map {
            Some(def_map) => visualize::collect(&out, def_map, context.sources()),
            None => Ok(()),
        },
        visualize::resolve(&out, compiler.crates(), root, context.sources()),
        match (def_map, data) {
            (Some(def_map), Some(data)) => visualize::hir(&out, data.hir(), def_map),
            _ => Ok(()),
        },
    ];
    let mut first_failure = None;
    for result in results {
        if let Err(error) = result {
            eprintln!("{error}");
            first_failure.get_or_insert(error);
        }
    }
    if let Some(error) = first_failure {
        return Err(error);
    }
    let Some(def_map) = def_map else {
        return Ok(());
    };

    println!(
        "{} files parsed, {} definitions collected, {} faults",
        parsed.files().len(),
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
    files: &utils::span::SourceMap,
) -> CompileResult {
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
