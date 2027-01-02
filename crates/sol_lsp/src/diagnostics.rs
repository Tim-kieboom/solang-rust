//! A check of one project, and its faults as the diagnostics of the protocol.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use compiler::{CompileFault, Compiler, Mode};
use faults::FaultMode;
use serde_json::{Value, json};
use utils::span::{SourceMap, Span, SpanLine};

use crate::documents::Documents;
use crate::{project, uri};

/// What `sol check` finds in the project of `folder`, by the file it is in. A fault in `std` or without a place
/// is put at the start of the root file.
pub(crate) fn check(
    folder: &Path,
    mode: Mode,
    documents: &Documents,
) -> BTreeMap<PathBuf, Vec<Value>> {
    let mut compiler = Compiler::new(mode);
    let mut failed = vec![];
    if let Err(fault) = compiler.load_standard() {
        failed.push(fault);
    } else if let Err(fault) =
        compiler.compile_crate_with(&project::name_of(folder), folder, documents)
    {
        failed.push(fault);
    }

    let sources = compiler.ast_context().sources();
    let mut found: BTreeMap<PathBuf, Vec<Value>> = BTreeMap::new();
    for fault in compiler.faults().iter().chain(&failed) {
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
    let range = json!({"start": position(text, span.start), "end": position(text, span.end)});
    Some((path.to_path_buf(), range))
}

fn start_of_file() -> Value {
    let start = json!({"line": 0, "character": 0});
    json!({"start": start, "end": start})
}

/// A span counts lines from 1 and columns in characters, the protocol lines from 0 and columns in UTF-16 units.
fn position(text: &str, at: SpanLine) -> Value {
    let line = at.line.saturating_sub(1);
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text
        .split('\n')
        .flat_map(|part| part.strip_suffix('\r').unwrap_or(part).split('\r'));
    let content = lines.nth(line).unwrap_or_default();
    let mut characters = content.chars();
    let before: usize = characters
        .by_ref()
        .take(at.offset)
        .map(char::len_utf16)
        .sum();
    // a column past the end of the line stays as far past it
    let past = at.offset.saturating_sub(content.chars().count());
    json!({"line": line, "character": before + past})
}
