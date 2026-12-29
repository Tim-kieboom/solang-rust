//! `sol check`, and the compilation every command that needs one starts with.

use std::path::Path;
use std::process::ExitCode;

use ast::CrateId;
use compiler::{Compiler, Mode};

use crate::project::{self, Project};
use crate::report::{Failure, Report};

pub(crate) fn run(start: Option<&Path>, tests: bool, report: &Report) -> Result<ExitCode, Failure> {
    let project = project::load(start, report)?;
    let mode = if tests { Mode::Test } else { Mode::Normal };
    compile(&project, mode, report)?;
    Ok(ExitCode::SUCCESS)
}

/// Compiles the project and writes its faults. A warning alone is no failure.
pub(crate) fn compile(
    project: &Project,
    mode: Mode,
    report: &Report,
) -> Result<(Compiler, CrateId), Failure> {
    let mut compiler = Compiler::new(mode);
    if let Err(fault) = compiler.load_standard() {
        report.compile_fault(&compiler, &fault);
        return Err(Failure::Shown);
    }
    let compiled = compiler.compile_crate(&project.manifest.name, &project.folder);
    report.compiler_faults(&compiler);
    match compiled {
        Ok(krate) if compiler.error_count() == 0 => Ok((compiler, krate)),
        Ok(_) => Err(Failure::Shown),
        Err(fault) => {
            report.compile_fault(&compiler, &fault);
            Err(Failure::Shown)
        }
    }
}
