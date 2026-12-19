//! Parses every file of a crate. One bad file never stops the others: every problem becomes a fault of the
//! crate and the walk goes on.

use std::{
    fs,
    path::{Path, PathBuf},
};

use ast::{Fault, FaultKind, GlobalContext, PathError};
use utils::{
    collections::shared_str::SharedStrFactory,
    fault::Faultable,
    span::{FileId, Span},
};

use crate::discover::{Mode, discover};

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
}

/// Finds and parses the crate in `crate_folder`: its `src/` and, in [`Mode::Test`], its `tests/`.
///
/// Nothing stops the walk. A folder or file that cannot be read, a file that fails to parse and a missing
/// root file are all faults of the root crate of `context`, and every other file is still parsed.
pub fn parse_crate(
    crate_folder: &Path,
    mode: Mode,
    context: &mut GlobalContext,
    factory: &mut SharedStrFactory,
) -> ParsedCrate {
    let discovery = discover(crate_folder, mode);
    let crate_id = context.root();
    let mut parsed = ParsedCrate::default();

    for error in discovery.unreadable {
        report(context, FaultKind::from(error));
    }

    if !discovery.has_root_file {
        report(context, FaultKind::MissingCrateRoot);
    }

    for source_file in discovery.files {
        let source = match fs::read(&source_file.path) {
            Ok(source) => source,
            Err(error) => {
                let error = PathError::new(error, &source_file.path);
                report(context, FaultKind::from(error));
                continue;
            }
        };

        let id = match context.root_crate_mut().insert_file(&source_file.path) {
            Ok(id) => id,
            Err(fault) => {
                context.root_crate_mut().faults.push(fault);
                continue;
            }
        };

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

fn report(context: &mut GlobalContext, kind: FaultKind) {
    let fault = Fault::new_error(kind, Span::new_error());
    context.root_crate_mut().faults.push(fault);
}
