// `Fault` carries a span, a kind and a debug backtrace: boxing it would touch every `?` of the parser, and the error path is cold.
#![allow(clippy::result_large_err)]
mod error;
mod visualize;

use crate::error::CompileResult;
use compiler::Compiler;
use faults::DisplayErrorMode;
use std::process::ExitCode;
use std::{path::PathBuf, sync::LazyLock};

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
    let mut input = Input::new();
    let result = run(&mut input);
    if let Err(err) = &result {
        eprintln!("{}", err.display(input.sources(), ERROR_MODE));
        return ExitCode::FAILURE;
    }

    if any_fault(&input) {
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn run(input: &mut Input) -> CompileResult {
    let Input { compiler, package } = input;

    // canonical, so the `// file` headers do not show `crates/tester/../../testMol`
    let folder = TEST_PROJECTS_PATH.join(&package);
    let project = folder.canonicalize().unwrap_or(folder);

    compiler.load_standard()?;
    let output = project.join("output");

    let compiled = compiler.compile_crate(&package, project);
    let sources = compiler.ast_context().sources();

    for fault in compiler.faults() {
        eprintln!("{}", fault.display(sources, ERROR_MODE));
    }

    visualize::write_fault_log(&output, compiler, sources)?;

    let root = compiled?;
    let Some(data) = compiler.crate_data(root) else {
        return Ok(());
    };

    if let Some(errors) = visualize::compiled(&output, root, compiler) {
        let mut first_failure = None;
        for error in errors {
            eprintln!("{error}");
            first_failure.get_or_insert(error);
        }

        if let Some(error) = first_failure {
            return Err(error);
        }
    }

    let Some(def_map) = compiler.crates().get(root) else {
        return Ok(());
    };

    println!(
        "{} files parsed, {} definitions collected, {} faults",
        data.parsed().files().len(),
        def_map.definitions().len(),
        compiler.faults().len()
    );
    Ok(())
}

struct Input {
    compiler: Compiler,
    package: String,
}
impl Input {
    fn new() -> Input {
        let package = std::env::args()
            .nth(1)
            .unwrap_or_else(|| DEFAULT_PACKAGE.to_string());

        Input {
            package,
            compiler: Compiler::new(COMPILER_MODE),
        }
    }

    fn sources(&self) -> &utils::span::SourceMap {
        self.compiler.ast_context().sources()
    }
}

fn any_fault(input: &Input) -> bool {
    !input.compiler.faults().is_empty()
}
