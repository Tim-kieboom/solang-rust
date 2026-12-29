//! `sol clean`: removes `target/` of the project that was found.

use std::path::Path;
use std::process::ExitCode;

use crate::project;
use crate::report::{Failure, Report};

pub(crate) fn run(start: Option<&Path>, report: &Report) -> Result<ExitCode, Failure> {
    // a `Sol.toml` with faults still says where the project is
    let target = project::find(start, report)?.join(project::TARGET_FOLDER);
    match std::fs::remove_dir_all(&target) {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(ExitCode::SUCCESS),
        Err(error) => Err(Failure::Message(format!("`{}`: {error}", target.display()))),
    }
}
