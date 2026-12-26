//! The text of a fault below its header: where it is, the source lines of its places, its notes and fixes.

use std::fmt::{Formatter, Result};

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

/// `  at path:line:column`, lines and columns counted from 1; `false` when the span is in no file.
fn display_location(f: &mut Formatter<'_>, files: &SourceMap, span: &Span) -> Option<Result> {
    let path = files.get(span.path).ok()?;
    let path = path.as_os_str().to_string_lossy();
    Some(if span.start.line == 0 {
        write!(f, "  at {path}")
    } else {
        write!(
            f,
            "  at {path}:{}:{}",
            span.start.line,
            span.start.offset + 1
        )
    })
}

fn display_locations(f: &mut Formatter<'_>, files: &SourceMap, marks: &[Mark]) -> Result {
    for (index, mark) in marks.iter().enumerate() {
        let Some(written) = display_location(f, files, &mark.span) else {
            continue;
        };
        written?;
        // what is said at the span of the fault is already the message
        match mark.message {
            Some(message) if index > 0 => writeln!(f, ": {message}")?,
            _ => writeln!(f)?,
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
    let width = marks
        .iter()
        .map(|mark| mark.span.end.line)
        .max()
        .map_or(1, digits)
        + 2;

    for file in order {
        let mut here: Vec<Mark> = marks
            .iter()
            .filter(|mark| mark.span.path == file)
            .copied()
            .collect();
        // the location named is the first mark of the file as it was given: the span of the fault in its own
        let Some(written) = here
            .first()
            .and_then(|mark| display_location(f, files, &mark.span))
        else {
            continue;
        };
        written?;
        writeln!(f)?;

        let Some(source) = files.text(file) else {
            continue;
        };
        here.sort_by_key(|mark| (mark.span.start.line, mark.span.start.offset));
        display_lines(f, source, &here, width, mode)?;
    }
    Ok(())
}

fn display_lines(
    f: &mut Formatter<'_>,
    source: &str,
    marks: &[Mark],
    width: usize,
    mode: DisplayErrorMode,
) -> Result {
    let (text_color, default) = if mode.contains(DisplayErrorMode::WITH_COLOR) {
        (colors::BRIGHT_WHITE, colors::DEFAULT)
    } else {
        ("", "")
    };
    let lines: Vec<&str> = source.lines().collect();
    let gutter = width + 1;
    // marks of one line share the line above them
    let mut shown = 0;

    for mark in marks {
        let Span { start, end, .. } = mark.span;
        if start.line == 0 || end.line == 0 {
            continue;
        }
        for number in start.line..=end.line {
            let Some(line) = lines.get(number - 1) else {
                break;
            };
            if number > shown {
                writeln!(f, "{text_color}{number:>width$}.│ {line}{default}")?;
                shown = number;
            }

            // offsets are columns counted in characters from 0: the first line is marked from the start of the span,
            // the last up to its end, and a line in between whole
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
    Ok(())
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
