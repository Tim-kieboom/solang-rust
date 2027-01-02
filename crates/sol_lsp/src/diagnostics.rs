//! The faults of a check as the diagnostics of the protocol.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use compiler::CompileFault;
use faults::FaultMode;
use serde_json::{Value, json};
use utils::span::{SourceMap, Span};

use crate::compile::Compiled;
use crate::{position, project, uri};

/// What was found in the project of `folder`, by the file it is in. A fault in `std` or without a place is put
/// at the start of the root file.
pub(crate) fn of(folder: &Path, compiled: &Compiled) -> BTreeMap<PathBuf, Vec<Value>> {
    let sources = compiled.compiler.ast_context().sources();
    let mut found: BTreeMap<PathBuf, Vec<Value>> = BTreeMap::new();
    for fault in compiled.compiler.faults().iter().chain(&compiled.failed) {
        let place = place_of(sources, folder, *fault.span());
        let (path, range) = match place {
            Some(place) => place,
            None => match project::root_file(folder) {
                Some(root) => (root, start_of_file()),
                None => continue,
            },
        };
        let diagnostic = diagnostic(sources, folder, fault, range);
        found.entry(path).or_default().push(diagnostic);
    }
    found
}

fn diagnostic(sources: &SourceMap, folder: &Path, fault: &CompileFault, range: Value) -> Value {
    let severity = match fault.mode() {
        FaultMode::Error => 1,
        FaultMode::Warning => 2,
        FaultMode::Note => 3,
    };
    let details = fault.details();
    let mut message = fault.message();
    let more = details.primary().into_iter();
    for line in more.chain(details.notes().iter().map(|note| &**note)) {
        message.push('\n');
        message.push_str(line);
    }
    for fix in details.fixes() {
        message.push_str("\nhelp: ");
        message.push_str(&fix.message);
    }
    let related: Vec<Value> = details
        .labels()
        .iter()
        .filter_map(|label| {
            let (path, range) = place_of(sources, folder, label.span)?;
            Some(json!({
                "location": {"uri": uri::from_path(&path), "range": range},
                "message": &*label.message,
            }))
        })
        .collect();
    json!({
        "range": range,
        "severity": severity,
        "code": fault.name(),
        "source": "sol",
        "message": message,
        "relatedInformation": related,
    })
}

/// The file and the range of `span`, when it is in a file of the project.
fn place_of(sources: &SourceMap, folder: &Path, span: Span) -> Option<(PathBuf, Value)> {
    let path = sources.get(span.path).ok()?;
    if !path.starts_with(folder) {
        return None;
    }
    let text = sources.text(span.path)?;
    Some((path.to_path_buf(), position::range_of(text, span)))
}

fn start_of_file() -> Value {
    let start = json!({"line": 0, "character": 0});
    json!({"start": start, "end": start})
}
