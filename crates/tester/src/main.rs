// `Fault` carries a span, a kind and a debug backtrace: boxing it would touch every `?` of the parser, and the error path is cold.
#![allow(clippy::result_large_err)]
mod error;
#[cfg(feature = "llvm")]
mod executable;
mod visualize;

use crate::error::CompileResult;
use compiler::{Compiler, RunError, Timings};
use faults::DisplayErrorMode;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use std::{path::PathBuf, sync::LazyLock};

const COMPILER_MODE: compiler::Mode = compiler::Mode::Test;
static TEST_PROJECTS_PATH: LazyLock<PathBuf> =
    LazyLock::new(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testSolang")));

/// The package of `testSolang/` to compile when none is named on the command line.
const DEFAULT_PACKAGE: &str = "compiler";

const ERROR_MODE: DisplayErrorMode = DisplayErrorMode::NONE
    // .add(DisplayErrorMode::WITH_BACKTRACE)
    .add(DisplayErrorMode::WITH_PREVIEW)
    .add(DisplayErrorMode::WITH_COLOR);

/// The same display as the terminal, without colour.
const LOG_MODE: DisplayErrorMode = DisplayErrorMode::NONE.add(DisplayErrorMode::WITH_PREVIEW);

fn main() -> ExitCode {
    let mut input = Input::new();
    match run(&mut input) {
        Ok(ended) if !any_fault(&input) => ended,
        Ok(_) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("{}", err.display(input.sources(), ERROR_MODE));
            ExitCode::FAILURE
        }
    }
}

/// Compiles the package, writes its printouts and, when there is no fault, runs its `main`. With the `llvm`
/// feature it first builds its executable.
fn run(input: &mut Input) -> CompileResult<ExitCode> {
    let Input { compiler, package } = input;

    // canonical, so the `// file` headers do not show `crates/tester/../../testSolang`
    let folder = TEST_PROJECTS_PATH.join(&package);
    let project = folder.canonicalize().unwrap_or(folder);

    let started = Instant::now();
    compiler.load_standard()?;
    let output = project.join("output");

    let compiled = compiler.compile_crate(package, project);
    let compiling = started.elapsed();
    let sources = compiler.ast_context().sources();

    for fault in compiler.faults() {
        eprintln!("{}", fault.display(sources, ERROR_MODE));
    }

    visualize::write_fault_log(&output, compiler, sources)?;

    let root = compiled?;
    let Some(data) = compiler.crate_data(root) else {
        return Ok(ExitCode::SUCCESS);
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
        return Ok(ExitCode::SUCCESS);
    };

    println!(
        "[{} files parsed, {} definitions collected, {} faults]\n",
        data.parsed().files().len(),
        def_map.definitions().len(),
        compiler.faults().len()
    );

    if compiler.error_count() > 0 {
        print_times(compiler.timings(), compiling, None);
        return Ok(ExitCode::SUCCESS);
    }
    #[cfg(feature = "llvm")]
    {
        let started = Instant::now();
        let built = executable::build(compiler, root, &output.join(package.as_str()));
        print_times(compiler.timings(), compiling, Some(started.elapsed()));
        if let Err(error) = built {
            eprintln!("no executable: {error}");
            run_main(compiler, root);
            return Ok(ExitCode::FAILURE);
        }
    }
    #[cfg(not(feature = "llvm"))]
    print_times(compiler.timings(), compiling, None);
    Ok(run_main(compiler, root))
}

/// Says how long each stage took and all of it together. `compiling` is the time of `std` and the package,
/// `building` that of the executable, when there is one.
fn print_times(timings: Timings, compiling: Duration, building: Option<Duration>) {
    for (stage, took) in timings.stages() {
        print_time(stage.name(), took);
    }
    print_time("other", compiling.saturating_sub(timings.total()));
    if let Some(building) = building {
        print_time("LLVM and linking", building);
    }
    print_time("total", compiling + building.unwrap_or_default());
    println!();
}

fn print_time(what: &str, took: Duration) {
    println!("{what:<18}{:>9.1} ms", took.as_secs_f64() * 1000.0);
}

/// Runs `main`, when there is one, with its output and error stream on those of the tester.
fn run_main(compiler: &Compiler, root: ast::CrateId) -> ExitCode {
    let mut output = std::io::stdout().lock();
    let mut errors = std::io::stderr();
    match compiler.run_main(root, &mut output, &mut errors) {
        // the program said why itself
        Some(Err(RunError::MainFailed)) => ExitCode::FAILURE,
        Some(Err(error)) => {
            eprintln!("the run of `main` ended early: {error:?}");
            match error {
                // GRAMMAR 5.30: a `main` that panics
                RunError::Panic(_) | RunError::Panicked => ExitCode::from(101),
                _ => ExitCode::FAILURE,
            }
        }
        Some(Ok(leftover)) => {
            if leftover.allocations > 0 {
                eprintln!(
                    "still allocated at the end of the run: {} bytes in {} allocations",
                    leftover.bytes, leftover.allocations
                );
            }
            ExitCode::SUCCESS
        }
        None => ExitCode::SUCCESS,
    }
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
    input.compiler.error_count() > 0
}
