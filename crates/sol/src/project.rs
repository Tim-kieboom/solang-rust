//! Finding a project and its folders.

use std::path::{Path, PathBuf};

use faults::Faultable;
use utils::span::{SourceMap, Span};

use crate::manifest::{self, FILE_NAME, Manifest, ManifestFault, ManifestFaultKind};
use crate::report::{Failure, Report};

pub(crate) const TARGET_FOLDER: &str = "target";

pub(crate) struct Project {
    /// The folder of `Sol.toml`, from the current folder when it is in it, so that what `sol` says of
    /// `Sol.toml` and of `target/` stays short.
    pub(crate) folder: PathBuf,
    pub(crate) manifest: Manifest,
}

impl Project {
    #[cfg(feature = "llvm")]
    pub(crate) fn target(&self) -> PathBuf {
        self.folder.join(TARGET_FOLDER)
    }
}

/// The folder of the nearest `Sol.toml`: in `start`, or the current folder, or in one above it.
pub(crate) fn find(start: Option<&Path>, report: &Report) -> Result<PathBuf, Failure> {
    let current = current_folder()?;
    let start = match start {
        Some(start) => start
            .canonicalize()
            .map_err(|error| Failure::Message(format!("`{}`: {error}", start.display())))?,
        None => current.clone(),
    };
    let Some(folder) = start
        .ancestors()
        .find(|folder| folder.join(FILE_NAME).is_file())
    else {
        let kind = ManifestFaultKind::MissingManifest(start.display().to_string().into());
        report.fault(
            &ManifestFault::new_error(kind, Span::new_error()),
            &SourceMap::new(),
        );
        return Err(Failure::Shown);
    };
    Ok(folder
        .strip_prefix(&current)
        .unwrap_or(folder)
        .to_path_buf())
}

/// The project of [`find`], with its manifest read and checked against its folder.
pub(crate) fn load(start: Option<&Path>, report: &Report) -> Result<Project, Failure> {
    let folder = find(start, report)?;
    let path = folder.join(FILE_NAME);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| Failure::Message(format!("`{}`: {error}", path.display())))?;
    let mut sources = SourceMap::new();
    let file = sources.insert_with_text(&path, text.as_bytes());

    let faults = match manifest::parse(&text, file) {
        Ok(manifest) if has_root_file(&folder, &manifest) => {
            return Ok(Project { folder, manifest });
        }
        Ok(manifest) => {
            let kind = ManifestFaultKind::KindMismatch {
                kind: manifest.kind.as_str(),
                file: manifest.kind.root_file(),
            };
            vec![ManifestFault::new_error(kind, manifest.kind_span)]
        }
        Err(faults) => faults,
    };
    for fault in &faults {
        report.fault(fault, &sources);
    }
    Err(Failure::Shown)
}

pub(crate) fn current_folder() -> Result<PathBuf, Failure> {
    std::env::current_dir()
        .and_then(|folder| folder.canonicalize())
        .map_err(|error| Failure::Message(format!("the current folder: {error}")))
}

fn has_root_file(folder: &Path, manifest: &Manifest) -> bool {
    ["sol", "gol"].iter().any(|extension| {
        let name = format!("{}.{extension}", manifest.kind.root_file());
        folder.join("src").join(name).is_file()
    })
}
