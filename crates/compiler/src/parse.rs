//! Parses every file of a crate. One bad file never stops the others: every problem becomes a fault of the
//! crate and the walk goes on.

use faults::Faultable;
use std::path::{Path, PathBuf};

use ast::{AstContext, CrateId};

use crate::fault::PathError;
use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, Span, SpanLine},
};

use crate::{
    CompileFault, DriverFault, DriverFaultKind, FileSystem,
    conditional::leave_out,
    discover::{Mode, discover},
};

/// A file that was read and parsed (it may still have faults, they are in the crate).
#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub(crate) id: FileId,
    pub(crate) path: PathBuf,
    /// The package folder relative to the crate folder, see [`crate::SourceFile`].
    pub(crate) package: PathBuf,
    pub(crate) language: ast::Language,
    pub(crate) source: Vec<u8>,
    pub(crate) file: ast::File,
}

/// Every file that could be read, in parse order.
#[derive(Debug, Clone)]
pub struct ParsedCrate {
    pub(crate) krate: CrateId,
    pub(crate) files: Vec<ParsedFile>,
}

impl ParsedCrate {
    /// The start of the file of the root package that is named `stem`, such as `main`.
    pub(crate) fn root_file(&self, stem: &str) -> Option<Span> {
        let root = self.files.iter().find(|file| {
            file.package == Path::new("src") && file.path.file_stem() == Some(stem.as_ref())
        })?;
        Some(Span::new_line(root.id, SpanLine { line: 1, offset: 0 }))
    }
}

/// Finds and parses the crate in `crate_folder` of `file_system`: its `src/` and, in [`Mode::Test`], its `tests/`.
///
/// Nothing stops the walk. A folder or file that cannot be read, a file that fails to parse and a missing
/// root file are all faults of the root crate of `context`, and every other file is still parsed.
pub(crate) fn parse_crate_with(
    file_system: &impl FileSystem,
    crate_folder: &Path,
    mode: Mode,
    crate_id: CrateId,
    context: &mut AstContext,
    factory: &mut SharedStrFactory,
    faults: &mut Vec<CompileFault>,
) -> ParsedCrate {
    let discovery = discover(file_system, crate_folder, mode);
    let mut parsed = ParsedCrate {
        krate: crate_id,
        files: vec![],
    };

    for error in discovery.unreadable {
        parsed.report(faults, error);
    }

    for package in discovery.mixed {
        parsed.report(faults, DriverFaultKind::MixedPackage(package));
    }

    if !discovery.has_root_file {
        parsed.report(
            faults,
            DriverFaultKind::MissingCrateRoot(crate_folder.to_path_buf()),
        );
    }

    for source_file in discovery.files {
        let source = match file_system.read(&source_file.path) {
            Ok(source) => source,
            Err(error) => {
                parsed.report(faults, PathError::new(error, &source_file.path));
                continue;
            }
        };

        let full_path = match file_system.canonicalize(&source_file.path) {
            Ok(full_path) => full_path,
            Err(error) => {
                parsed.report(faults, PathError::new(error, &source_file.path));
                continue;
            }
        };
        let id = match context.insert_file(crate_id, full_path, &source) {
            Ok(id) => id,
            Err(error) => {
                parsed.report(faults, DriverFaultKind::Internal(error.to_string().into()));
                continue;
            }
        };

        match parser::parse_file_as(
            source_file.language,
            &source,
            id,
            crate_id,
            context,
            factory,
        ) {
            Ok(mut outcome) => {
                match context.get_crate_mut(crate_id) {
                    Ok(krate) => leave_out(&mut outcome.file, krate, mode, faults),
                    Err(error) => {
                        parsed.report(faults, DriverFaultKind::Internal(error.to_string().into()))
                    }
                }
                faults.extend(outcome.faults.into_iter().map(CompileFault::from));
                parsed.files.push(ParsedFile {
                    id,
                    path: source_file.path,
                    package: source_file.package,
                    language: source_file.language,
                    source,
                    file: outcome.file,
                });
            }
            Err(error) => faults.push(error.into()),
        }
    }

    parsed
}

impl ParsedFile {
    pub fn id(&self) -> FileId {
        self.id
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The package folder relative to the crate folder, see [`crate::SourceFile`].
    pub fn package(&self) -> &Path {
        &self.package
    }

    pub fn language(&self) -> ast::Language {
        self.language
    }

    pub fn source(&self) -> &[u8] {
        &self.source
    }

    pub fn file(&self) -> &ast::File {
        &self.file
    }
}

impl ParsedCrate {
    /// The crate these files were parsed into.
    pub fn krate(&self) -> CrateId {
        self.krate
    }

    pub fn files(&self) -> &[ParsedFile] {
        &self.files
    }

    fn report(&mut self, faults: &mut Vec<CompileFault>, kind: impl Into<DriverFaultKind>) {
        faults.push(DriverFault::new_error(kind, Span::new_error()).into());
    }
}
