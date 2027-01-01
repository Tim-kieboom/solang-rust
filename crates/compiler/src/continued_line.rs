//! A line that starts with `.` continues the one above (GRAMMAR 1.2), so a `.Variant` meant as a value of its
//! own is looked for on whatever ends that line, and the fault of it names a type that surprises. It says so.

use faults::Faultable;
use typeck::{TypeFault, TypeFaultKind};
use utils::span::SourceMap;

use crate::CompileFault;

const NOTE: &str = "a line that starts with `.` continues the line above: write `return` in front of it, \
                    or name the enum";

/// Adds the note to the faults of a variant that is looked for and is written at the start of a line.
pub(crate) fn note(faults: &mut [CompileFault], sources: &SourceMap) {
    for fault in faults {
        if let CompileFault::Type(typed) = fault
            && starts_its_line(typed, sources)
        {
            *typed = typed.clone().with_note(NOTE);
        }
    }
}

/// Whether the fault is an unknown variant whose `.` is the first thing on its line.
fn starts_its_line(fault: &TypeFault, sources: &SourceMap) -> bool {
    let TypeFaultKind::UnknownItem { name, .. } = &fault.kind else {
        return false;
    };
    // methods and fields are written in small letters, and a chain of them is meant as one
    if !name.starts_with(char::is_uppercase) {
        return false;
    }
    let line = fault.span.start.line.checked_sub(1);
    let text = sources.text(fault.span.path);
    let written = line
        .zip(text)
        .and_then(|(line, text)| text.lines().nth(line));
    written
        .and_then(|written| written.trim_start().strip_prefix('.'))
        .is_some_and(|rest| rest.starts_with(&**name))
}
