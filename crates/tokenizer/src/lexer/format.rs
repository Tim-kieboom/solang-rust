//! The pieces of an f-string. Its token keeps the body as written; the parser asks for the pieces and lexes each
//! `{..}` again from where it stands, so that spans and faults are those of the file.

use utils::span::{FileId, Span, SpanLine};

use super::{Lexer, char_at, string_char::Escape, string_char::StringMode};
use crate::error::TokenFault;

/// A part of the body of an f-string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatPiece {
    /// text, with its escapes resolved and `{{` and `}}` as single braces
    Text(String),
    /// `{expression}` or `{expression:spec}`
    Hole(Hole),
    /// a `}` that closes nothing and is not written twice
    Stray(Span),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hole {
    /// where the expression is in the source: what [`crate::Cursor::hole`] reads
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) position: SpanLine,
    /// what follows the `:`, as written
    pub spec: Option<String>,
    /// the `{..}` in the spec, in order
    pub spec_holes: Vec<Hole>,
}

/// The pieces of the `f".."` at `span` of `source`, whose body is `length` bytes.
pub(crate) fn pieces<F: From<TokenFault>>(
    source: &[u8],
    file: FileId,
    span: Span,
    length: usize,
    faults: &mut Vec<F>,
) -> Vec<FormatPiece> {
    // the `f` and the quote
    let start = byte_of(source, span.start) + 2;
    let position = SpanLine {
        line: span.start.line,
        offset: span.start.offset + 2,
    };
    let end = (start + length).min(source.len());
    Lexer::at(&source[..end], file, start, position).format_pieces(faults)
}

/// The byte at which `position`, a line and a column in characters, stands.
fn byte_of(source: &[u8], position: SpanLine) -> usize {
    let mut offset = if source.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    let mut line = 1;
    while line < position.line {
        let Some((ch, size)) = char_at(source, offset) else {
            return offset;
        };
        offset += size;
        if ch == '\n' || (ch == '\r' && source.get(offset) != Some(&b'\n')) {
            line += 1;
        }
    }
    for _ in 0..position.offset {
        offset += char_at(source, offset).map_or(0, |(_, size)| size);
    }
    offset
}

impl Lexer<'_> {
    fn format_pieces<F: From<TokenFault>>(&mut self, faults: &mut Vec<F>) -> Vec<FormatPiece> {
        let mut pieces = Vec::new();
        let mut text = Vec::new();
        while let Some(ch) = self.next_char_tracked(faults) {
            match ch {
                '{' | '}' if self.peek_char() == Some(ch) => {
                    self.next_char(faults);
                    text.push(ch as u8);
                }
                '{' => {
                    push_text(&mut pieces, &mut text);
                    pieces.push(FormatPiece::Hole(self.hole(faults)));
                }
                '}' => {
                    let start = self.current_start();
                    pieces.push(FormatPiece::Stray(self.new_span(start)));
                }
                '\\' => match self.parse_escape(StringMode::Text, faults) {
                    Ok(Escape::Char(ch)) => super::string_char::push_char(&mut text, ch),
                    Ok(Escape::Byte(byte)) => text.push(byte),
                    Ok(Escape::Skip) => (),
                    Err(fault) => faults.push(fault.into()),
                },
                ch => super::string_char::push_char(&mut text, ch),
            }
        }
        push_text(&mut pieces, &mut text);
        pieces
    }

    /// From after the `{` to after its `}`.
    fn hole<F: From<TokenFault>>(&mut self, faults: &mut Vec<F>) -> Hole {
        let start = self.offset;
        let position = self.span_line;
        let mut depth = 0_usize;
        let mut colon = None;
        let mut spec_holes = Vec::new();
        let mut end = self.offset;
        while let Some(ch) = self.next_char_tracked(faults) {
            match ch {
                '"' => self.skip_quoted('"', faults),
                // a `char`, not a lifetime
                '\'' if self.peek_char() == Some('\\')
                    || self.peek_multiple_char(2) == Some('\'') =>
                {
                    self.skip_quoted('\'', faults);
                }
                '{' if depth == 0 && colon.is_some() => spec_holes.push(self.hole(faults)),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                '}' if depth > 0 => depth -= 1,
                '}' => break,
                ':' if depth == 0 && colon.is_none() => colon = Some(self.offset - 1),
                _ => (),
            }
            end = self.offset;
        }
        let spec =
            colon.map(|colon| String::from_utf8_lossy(&self.source[colon + 1..end]).into_owned());
        Hole {
            start,
            end: colon.unwrap_or(end),
            position,
            spec,
            spec_holes,
        }
    }

    fn skip_quoted<F: From<TokenFault>>(&mut self, quote: char, faults: &mut Vec<F>) {
        while let Some(ch) = self.next_char_tracked(faults) {
            if ch == '\\' {
                self.next_char_tracked(faults);
            } else if ch == quote {
                return;
            }
        }
    }
}

fn push_text(pieces: &mut Vec<FormatPiece>, text: &mut Vec<u8>) {
    if !text.is_empty() {
        let text = String::from_utf8_lossy(&std::mem::take(text)).into_owned();
        pieces.push(FormatPiece::Text(text));
    }
}
