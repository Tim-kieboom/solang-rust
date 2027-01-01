//! The executable of a program: an object file from the LLVM backend, linked with the runtime in C that
//! `build.rs` compiled, by `cc` or by what the environment variable `CC` names.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use ast::CrateId;
use thiserror::Error;

use crate::{Compiler, Optimization};

/// Why there is no executable of a program that has no fault.
#[derive(Debug, Error)]
pub enum BuildError {
    #[error("`{}`: {error}", object.display())]
    Codegen {
        object: PathBuf,
        error: llvm::CodegenError,
    },
    #[error("`{}` does not run: {error}", linker.to_string_lossy())]
    LinkerNotRun {
        linker: OsString,
        error: std::io::Error,
    },
    #[error("linking failed")]
    LinkFailed,
}

impl Compiler {
    /// Builds the executable of the program that runs `main` of `krate` at `path`, whose folder exists. The object
    /// file is left next to it. `None` as for [`Compiler::run_main`].
    pub fn build_executable(
        &self,
        krate: CrateId,
        optimization: Optimization,
        path: &Path,
    ) -> Option<Result<(), BuildError>> {
        let linker = std::env::var_os("CC").filter(|linker| !linker.is_empty());
        let linker = linker.unwrap_or_else(|| "cc".into());
        self.build_executable_with(krate, optimization, path, &linker)
    }

    pub(crate) fn build_executable_with(
        &self,
        krate: CrateId,
        optimization: Optimization,
        path: &Path,
        linker: &OsStr,
    ) -> Option<Result<(), BuildError>> {
        let object = path.with_extension("o");
        let emitted = self.emit_main(krate, optimization, &object)?;
        Some(match emitted {
            Ok(()) => link(linker, &object, path),
            Err(error) => Err(BuildError::Codegen { object, error }),
        })
    }
}

/// What a program calls that is written in C, the files of `std.fs`, as `build.rs` compiled it.
const FILES_RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/files.o"));

fn link(linker: &OsStr, object: &Path, path: &Path) -> Result<(), BuildError> {
    // beside the object file, as that folder is of this build
    let runtime = object.with_extension("files.o");
    std::fs::write(&runtime, FILES_RUNTIME).map_err(|error| BuildError::LinkerNotRun {
        linker: linker.to_owned(),
        error,
    })?;
    let linked = Command::new(linker)
        .arg(object)
        .arg(&runtime)
        .arg("-o")
        .arg(path)
        .arg("-lm")
        .status()
        .map_err(|error| BuildError::LinkerNotRun {
            linker: linker.to_owned(),
            error,
        })?;
    if !linked.success() {
        return Err(BuildError::LinkFailed);
    }
    Ok(())
}
