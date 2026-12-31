//! `sol`, the command for a sol project (docs/PROJECT.md): it reads `Sol.toml`, which the compiler never does,
//! and passes on what it says.

// a fault carries a span, a kind and a debug backtrace, and the error path is cold
#![allow(clippy::result_large_err)]

#[cfg(feature = "llvm")]
mod build;
mod check;
mod clean;
mod cli;
mod explain;
mod manifest;
mod new;
mod project;
mod report;
mod run;
mod test;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::{Cli, Command};
use crate::report::{Failure, Report};

fn main() -> ExitCode {
    // a wrong command line ends here, with status 2
    let Cli { color, command } = Cli::parse();
    let report = Report::new(color);
    let ended = match command {
        Command::New { folder, options } => new::new(&folder, &options, &report),
        Command::Init { options } => new::init(&options, &report),
        Command::Check { tests, project } => check::run(project.path(), tests, &report),
        Command::Build { release, project } => build_command(project.path(), release, &report),
        Command::Run(arguments) => run::run(&arguments, &report),
        Command::Test { project } => test::run(project.path(), &report),
        Command::Clean { project } => clean::run(project.path(), &report),
        Command::Explain { fault } => explain::run(&fault),
    };
    ended.unwrap_or_else(|failure| {
        report.failure(&failure);
        ExitCode::FAILURE
    })
}

#[cfg(feature = "llvm")]
fn build_command(
    start: Option<&std::path::Path>,
    release: bool,
    report: &Report,
) -> Result<ExitCode, Failure> {
    let project = project::load(start, report)?;
    build::build(&project, release, report)?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(not(feature = "llvm"))]
fn build_command(
    _start: Option<&std::path::Path>,
    _release: bool,
    _report: &Report,
) -> Result<ExitCode, Failure> {
    Err(Failure::Message(format!(
        "this `sol` is built without LLVM and cannot build: get one that can with `{}`",
        report::INSTALL_WITH_LLVM
    )))
}
