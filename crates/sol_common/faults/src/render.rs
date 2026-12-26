//! The text of a fault below its header: where it is, the source lines of its places, its notes and fixes.

use std::{
    collections::BTreeSet,
    fmt::{Formatter, Result},
};

use utils::{
    colors,
    span::{FileId, SourceMap, Span},
};

use crate::{Details, DisplayErrorMode, FixSafety};

/// One place of a fault: its span, the character it is underlined with and what is said there.
#[derive(Clone, Copy)]
struct Mark<'a> {
    span: Span,
    underline: char,
    message: Option<&'a str>,
}

pub(crate) fn display_places(
    f: &mut Formatter<'_>,
    files: &SourceMap,
    span: &Span,
    details: &Details,
    mode: DisplayErrorMode,
) -> Result {
    let primary = Mark {
        span: *span,
        underline: '^',
        message: details.primary(),
    };
    let others = details.labels().iter().map(|label| Mark {
        span: label.span,
        underline: '-',
        message: Some(&label.message),
    });
    let marks: Vec<Mark> = std::iter::once(primary).chain(others).collect();

    if mode.contains(DisplayErrorMode::WITH_PREVIEW) {
        display_previews(f, files, &marks, mode)
    } else {
        display_locations(f, files, &marks)
    }
}

pub(crate) fn display_notes(f: &mut Formatter<'_>, details: &Details) -> Result {
    for note in details.notes() {
        writeln!(f, "  = note: {note}")?;
    }
    for fix in details.fixes() {
        let safety = match fix.safety {
            FixSafety::Safe => "safe",
            FixSafety::Suggested => "suggested",
        };
        writeln!(
            f,
            "  = help: {}: `{}` ({safety})",
            fix.message, fix.replacement
        )?;
    }
    Ok(())
}

/// `path:line:from - to`, lines and columns counted from 1, or `path` alone for a span that is nowhere in it;
/// `None` when the span is in no file.
pub(crate) fn location(files: &SourceMap, span: &Span) -> Option<String> {
    let path = files.get(span.path).ok()?;
    let path = path.as_os_str().to_string_lossy();
    let Span { start, end, .. } = *span;
    if start.line == 0 {
        return Some(path.into_owned());
    }
    let (line, from, to) = (start.line, start.offset + 1, end.offset + 1);
    Some(if start == end {
        format!("{path}:{line}:{from}")
    } else if line == end.line {
        format!("{path}:{line}:{from} - {to}")
    } else {
        format!("{path}:{line}:{from} - {}:{to}", end.line)
    })
}

/// The places besides the one of the fault, which the header names.
fn display_locations(f: &mut Formatter<'_>, files: &SourceMap, marks: &[Mark]) -> Result {
    for mark in marks.iter().skip(1) {
        let Some(at) = location(files, &mark.span) else {
            continue;
        };
        match mark.message {
            Some(message) => writeln!(f, "at {at}: {message}")?,
            None => writeln!(f, "at {at}")?,
        }
    }
    Ok(())
}

/// The places file by file, the one of the fault first, and in a file in the order of the source.
fn display_previews(
    f: &mut Formatter<'_>,
    files: &SourceMap,
    marks: &[Mark],
    mode: DisplayErrorMode,
) -> Result {
    let mut order: Vec<FileId> = Vec::new();
    for mark in marks {
        if !order.contains(&mark.span.path) {
            order.push(mark.span.path);
        }
    }

    for (index, file) in order.into_iter().enumerate() {
        let mut here: Vec<Mark> = marks
            .iter()
            .filter(|mark| mark.span.path == file)
            .copied()
            .collect();
        // the header names the file of the fault; another is named by the first of its places as given
        if index > 0 {
            let Some(at) = here.first().and_then(|mark| location(files, &mark.span)) else {
                continue;
            };
            writeln!(f, "at {at}:")?;
        }

        let Some(source) = files.text(file) else {
            continue;
        };
        here.sort_by_key(|mark| (mark.span.start.line, mark.span.start.offset));
        display_snippet(f, source, &here, mode)?;
    }
    Ok(())
}

/// The marked lines with the line before and after each, and a line under it all.
fn display_snippet(
    f: &mut Formatter<'_>,
    source: &str,
    marks: &[Mark],
    mode: DisplayErrorMode,
) -> Result {
    let (text_color, default) = if mode.contains(DisplayErrorMode::WITH_COLOR) {
        (colors::BRIGHT_WHITE, colors::DEFAULT)
    } else {
        ("", "")
    };
    let lines: Vec<&str> = source.lines().collect();
    let numbers: BTreeSet<usize> = marks
        .iter()
        .map(|mark| (mark.span.start.line, mark.span.end.line))
        .filter(|&(start, end)| start != 0 && end != 0)
        .flat_map(|(start, end)| (start - 1).max(1)..=(end + 1).min(lines.len()))
        .collect();
    let Some(&last) = numbers.last() else {
        return Ok(());
    };
    let width = digits(last) + 2;
    let gutter = width + 1;
    let mut longest = 0;

    for number in numbers {
        let Some(line) = lines.get(number - 1) else {
            break;
        };
        longest = longest.max(line.chars().count());
        writeln!(f, "{text_color}{number:>width$}.│ {line}{default}")?;
        for mark in marks {
            let Span { start, end, .. } = mark.span;
            if number < start.line || number > end.line {
                continue;
            }
            // offsets are columns counted in characters from 0: the first line is marked from the start of the
            // span, the last up to its end, and a line in between whole
            let from = if number == start.line {
                start.offset
            } else {
                0
            };
            let to = if number == end.line {
                end.offset
            } else {
                line.chars().count()
            };
            let underline = mark
                .underline
                .to_string()
                .repeat(to.saturating_sub(from).max(1));
            let message = match mark.message {
                Some(message) if number == end.line => message,
                _ => "",
            };
            let space = if message.is_empty() { "" } else { " " };
            writeln!(
                f,
                "{text_color}{:gutter$}│ {}{underline}{space}{message}{default}",
                "",
                padding(line, from)
            )?;
        }
    }
    writeln!(f, "{text_color}{:gutter$}└──{:─<longest$}{default}", "", "")
}

/// What stands in front of an underline: a space for every character of `line` before `columns`, and a tab where
/// the line has one, so it stays under the text.
fn padding(line: &str, columns: usize) -> String {
    let mut padding: String = line
        .chars()
        .take(columns)
        .map(|ch| if ch == '\t' { '\t' } else { ' ' })
        .collect();
    // a span that starts past the end of its line
    let missing = columns.saturating_sub(padding.chars().count());
    padding.push_str(&" ".repeat(missing));
    padding
}

fn digits(number: usize) -> usize {
    (number.checked_ilog10().unwrap_or(0) + 1) as usize
}
