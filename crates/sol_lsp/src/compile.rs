//! A check of one project, as `sol check` does it.

use std::path::Path;

use ast::CrateId;
use compiler::{CompileFault, Compiler, Mode};

use crate::documents::Documents;
use crate::project;

/// What a check leaves behind, for the diagnostics and for what is asked about the code afterwards.
pub(crate) struct Compiled {
    pub(crate) compiler: Compiler,
    /// `None` when the crate could not be compiled at all
    pub(crate) krate: Option<CrateId>,
    /// what stopped the compiler, which is not among its faults
    pub(crate) failed: Option<CompileFault>,
}

pub(crate) fn compile(folder: &Path, mode: Mode, documents: &Documents) -> Compiled {
    let mut compiler = Compiler::new(mode);
    let mut krate = None;
    let mut failed = None;
    if let Err(fault) = compiler.load_standard() {
        failed = Some(fault);
    } else {
        match compiler.compile_crate_with(&project::name_of(folder), folder, documents) {
            Ok(compiled) => krate = Some(compiled),
            Err(fault) => failed = Some(fault),
        }
    }
    Compiled {
        compiler,
        krate,
        failed,
    }
}
