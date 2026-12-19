//! Parses every file of a crate. One bad file never stops the others: every problem becomes a fault of the
//! crate and the walk goes on.

use std::path::{Path, PathBuf};

use ast::{GlobalContext, PathError};
use utils::{
    collections::shared_str::SharedStrFactory,
    fault::Faultable,
    span::{FileId, Span},
};

use crate::{
    DiskFileSystem, DriverFault, DriverFaultKind, FileSystem,
    discover::{Mode, discover},
};

/// A file that was read and parsed (it may still have faults, they are in the crate).
#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub id: FileId,
    pub path: PathBuf,
    /// The package folder relative to the crate folder, see [`crate::SourceFile`].
    pub package: PathBuf,
    pub source: Vec<u8>,
    pub file: ast::File,
}

/// Every file that could be read, in parse order.
#[derive(Debug, Clone, Default)]
pub struct ParsedCrate {
    pub files: Vec<ParsedFile>,
    /// What went wrong while finding and reading the files. The faults of the parser are in the crate of the
    /// context, [`crate::compile_faults`] returns both.
    pub faults: Vec<DriverFault>,
}

/// Finds and parses the crate in `crate_folder` on disk, see [`parse_crate_with`].
pub fn parse_crate(
    crate_folder: &Path,
    mode: Mode,
    context: &mut GlobalContext,
    factory: &mut SharedStrFactory,
) -> ParsedCrate {
    parse_crate_with(&DiskFileSystem, crate_folder, mode, context, factory)
}

/// Finds and parses the crate in `crate_folder` of `file_system`: its `src/` and, in [`Mode::Test`], its `tests/`.
///
/// Nothing stops the walk. A folder or file that cannot be read, a file that fails to parse and a missing
/// root file are all faults of the root crate of `context`, and every other file is still parsed.
pub fn parse_crate_with(
    file_system: &impl FileSystem,
    crate_folder: &Path,
    mode: Mode,
    context: &mut GlobalContext,
    factory: &mut SharedStrFactory,
) -> ParsedCrate {
    let discovery = discover(file_system, crate_folder, mode);
    let crate_id = context.root();
    let mut parsed = ParsedCrate::default();

    for error in discovery.unreadable {
        parsed.report(error);
    }

    if !discovery.has_root_file {
        parsed.report(DriverFaultKind::MissingCrateRoot);
    }

    for source_file in discovery.files {
        let source = match file_system.read(&source_file.path) {
            Ok(source) => source,
            Err(error) => {
                parsed.report(PathError::new(error, &source_file.path));
                continue;
            }
        };

        let full_path = match file_system.canonicalize(&source_file.path) {
            Ok(full_path) => full_path,
            Err(error) => {
                parsed.report(PathError::new(error, &source_file.path));
                continue;
            }
        };
        let id = context.root_crate_mut().insert_file(full_path);

        match parser::parse_file(&source, id, crate_id, context, factory) {
            Ok(file) => parsed.files.push(ParsedFile {
                id,
                path: source_file.path,
                package: source_file.package,
                source,
                file,
            }),
            Err(fault) => context.root_crate_mut().faults.push(fault),
        }
    }

    parsed
}

impl ParsedCrate {
    fn report(&mut self, kind: impl Into<DriverFaultKind>) {
        self.faults
            .push(DriverFault::new_error(kind, Span::new_error()));
    }
}
