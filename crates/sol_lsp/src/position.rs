//! A span counts lines from 1 and columns in characters, the protocol lines from 0 and columns in UTF-16 units.

use serde_json::{Value, json};
use utils::span::{Span, SpanLine};

/// The range of `span` in `text`, the file it is in.
pub(crate) fn range_of(text: &str, span: Span) -> Value {
    json!({"start": of_span(text, span.start), "end": of_span(text, span.end)})
}

/// The position of the protocol at `at`.
fn of_span(text: &str, at: SpanLine) -> Value {
    let line = at.line.saturating_sub(1);
    let content = line_of(text, line);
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

/// The place in `text` that a position of the protocol names.
pub(crate) fn to_span(text: &str, line: usize, character: usize) -> SpanLine {
    let mut units = 0;
    let offset = line_of(text, line)
        .chars()
        .take_while(|next| {
            units += next.len_utf16();
            units <= character
        })
        .count();
    SpanLine {
        line: line + 1,
        offset,
    }
}

/// The line `line` of `text`, counted from 0, as the lexer splits them.
fn line_of(text: &str, line: usize) -> &str {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.split('\n')
        .flat_map(|part| part.strip_suffix('\r').unwrap_or(part).split('\r'))
        .nth(line)
        .unwrap_or_default()
}

/// What `span` covers of `text`, when it is on one line.
pub(crate) fn written(text: &str, span: Span) -> Option<String> {
    if span.start.line != span.end.line {
        return None;
    }
    let length = span.end.offset.checked_sub(span.start.offset)?;
    let line = line_of(text, span.start.line.checked_sub(1)?);
    Some(line.chars().skip(span.start.offset).take(length).collect())
}

/// The name that `at` is in or at the start of.
pub(crate) fn word_at(text: &str, at: SpanLine) -> Option<(Span, String)> {
    let line = line_of(text, at.line.checked_sub(1)?);
    let characters: Vec<char> = line.chars().collect();
    let part = |next: &char| next.is_alphanumeric() || *next == '_';
    if !characters.get(at.offset).is_some_and(part) {
        return None;
    }
    let start = characters[..at.offset]
        .iter()
        .rposition(|next| !part(next))
        .map_or(0, |before| before + 1);
    let word: String = characters[start..]
        .iter()
        .take_while(|next| part(next))
        .collect();
    let span = Span {
        path: utils::span::FileId::ERROR,
        start: SpanLine {
            line: at.line,
            offset: start,
        },
        end: SpanLine {
            line: at.line,
            offset: start + word.chars().count(),
        },
    };
    Some((span, word))
}
