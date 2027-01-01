//! `sol build`, and the `sol run` that starts what it built.

use std::path::PathBuf;
use std::process::{Command, ExitCode, ExitStatus};

use compiler::{Mode, Optimization};

use crate::check;
use crate::cli::RunArguments;
use crate::manifest::Kind;
use crate::project::Project;
use crate::report::{Failure, Report};

/// Builds `target/debug/<name>`, or the optimized one in `target/release/`. `None` for a library, which is
/// checked only.
pub(crate) fn build(
    project: &Project,
    release: bool,
    report: &Report,
) -> Result<Option<PathBuf>, Failure> {
    let (compiler, krate) = check::compile(project, Mode::Normal, report)?;
    let name = &project.manifest.name;
    if project.manifest.kind == Kind::Lib {
        report.say(format_args!(
            "checked `{name}`: a library has nothing to link"
        ));
        return Ok(None);
    }

    let (profile, optimization) = if release {
        ("release", Optimization::Full)
    } else {
        ("debug", Optimization::None)
    };
    let folder = project.target().join(profile);
    std::fs::create_dir_all(&folder)
        .map_err(|error| Failure::Message(format!("`{}`: {error}", folder.display())))?;
    let executable = folder.join(name);
    match compiler.build_executable(krate, optimization, &executable) {
        Some(Ok(())) => {
            report.say(format_args!("built {}", executable.display()));
            Ok(Some(executable))
        }
        Some(Err(error)) => {
            report.standard_faults(&compiler, krate);
            Err(Failure::Message(error.to_string()))
        }
        None => Err(Failure::Message("there is no `main` to build".into())),
    }
}

/// Builds the program and starts it, with the streams of `sol`; its status is that of the program.
pub(crate) fn run(
    project: &Project,
    arguments: &RunArguments,
    report: &Report,
) -> Result<ExitCode, Failure> {
    let Some(executable) = build(project, arguments.release, report)? else {
        return Ok(ExitCode::SUCCESS);
    };
    let failed =
        |error: std::io::Error| Failure::Message(format!("`{}`: {error}", executable.display()));
    // a path without a folder would be looked for in `PATH`
    let absolute = std::path::absolute(&executable).map_err(failed)?;
    let status = Command::new(absolute)
        .args(&arguments.arguments)
        .status()
        .map_err(failed)?;
    Ok(exit_code(status))
}

/// The status of the program, or 128 and the number of the signal that ended it.
fn exit_code(status: ExitStatus) -> ExitCode {
    #[cfg(unix)]
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    let signal: Option<i32> = None;
    let code = status
        .code()
        .or_else(|| signal.map(|signal| 128 + signal))
        .and_then(|code| u8::try_from(code).ok());
    code.map_or(ExitCode::FAILURE, ExitCode::from)
}
