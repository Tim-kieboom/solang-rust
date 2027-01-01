//! `sol run`: builds the program and starts it, or runs its `main` in the interpreter.

use std::process::ExitCode;

use compiler::{Mode, RunError};

use crate::check;
use crate::cli::RunArguments;
use crate::manifest::Kind;
use crate::project::{self, Project};
use crate::report::{Failure, Report};

/// The status of a program that panicked (GRAMMAR 5.30).
const PANICKED: u8 = 101;
/// The status of a program that called C's `abort`: 128 and the number of `SIGABRT`.
const ABORTED: u8 = 134;

pub(crate) fn run(arguments: &RunArguments, report: &Report) -> Result<ExitCode, Failure> {
    let project = project::load(arguments.project.path(), report)?;
    if project.manifest.kind == Kind::Lib {
        return Err(Failure::Message(
            "a library does not run: `kind` of this project is \"lib\"".into(),
        ));
    }

    let builds = cfg!(feature = "llvm") && !arguments.interpret;
    if !builds && !arguments.arguments.is_empty() {
        return Err(Failure::Message(
            "the interpreter takes no arguments for the program yet".into(),
        ));
    }
    #[cfg(feature = "llvm")]
    if builds {
        return crate::build::run(&project, arguments, report);
    }
    if !arguments.interpret {
        report.say(format_args!(
            "this `sol` is built without LLVM, so `run` interprets; to build executables: `{}`",
            crate::report::INSTALL_WITH_LLVM
        ));
    }
    interpret(&project, report)
}

fn interpret(project: &Project, report: &Report) -> Result<ExitCode, Failure> {
    let (compiler, krate) = check::compile(project, Mode::Normal, report)?;
    let mut output = std::io::stdout().lock();
    let mut errors = std::io::stderr();
    match compiler.run_main(krate, &mut output, &mut errors) {
        Some(Ok(_)) => Ok(ExitCode::SUCCESS),
        // the program said why itself
        Some(Err(RunError::MainFailed)) => Err(Failure::Shown),
        Some(Err(RunError::Panic(_) | RunError::Panicked)) => Ok(ExitCode::from(PANICKED)),
        Some(Err(RunError::Aborted)) => Ok(ExitCode::from(ABORTED)),
        Some(Err(error)) => {
            report.standard_faults(&compiler, krate);
            Err(Failure::Message(format!(
                "the run of `main` ended early: {error:?}"
            )))
        }
        None => Err(Failure::Message("there is no `main` to run".into())),
    }
}
