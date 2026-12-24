mod number;
mod string_char;
mod symbol;

use faults::{FaultMode, Faultable};
use std::str::FromStr;

use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, Span, SpanLine},
};

use crate::{
    error::{ParseError, TokenFault, TokenFaultKind, TokenResult},
    token::{
        DocComment, DocKind, Ident, Token, TokenKind, internal_type::InternalType, keyword::Keyword,
    },
};

pub(crate) struct LexerSnapshot {
    offset: usize,
    current: char,
    span_line: SpanLine,
}

#[derive(Debug, Clone)]
pub(crate) struct Lexer<'src> {
    file: FileId,
    offset: usize,
    current: char,
    source: &'src [u8],
    span_line: SpanLine,
    /// Source bytes before this offset were already checked, so re-lexing after a rewind reports nothing twice.
    reported_until: usize,
    /// `true` while inside a string, char or comment: a bidi control is only a warning there.
    in_text: bool,
    checked_utf8: bool,
}
impl<'src> Lexer<'src> {
    pub fn new(source: &'src [u8], file: FileId) -> Self {
        // a byte order mark at the very start is skipped
        let bom = if source.starts_with(&[0xEF, 0xBB, 0xBF]) {
            3
        } else {
            0
        };
        Self {
            span_line: SpanLine { line: 1, offset: 0 },
            current: 0 as char,
            offset: bom,
            reported_until: 0,
            in_text: false,
            checked_utf8: false,
            source,
            file,
        }
    }

    pub(crate) fn save_snapshot(&self) -> LexerSnapshot {
        LexerSnapshot {
            offset: self.offset,
            current: self.current,
            span_line: self.span_line,
        }
    }

    pub(crate) fn load_snapshot(&mut self, snapshot: LexerSnapshot) {
        self.offset = snapshot.offset;
        self.current = snapshot.current;
        self.span_line = snapshot.span_line;
    }

    /// Returns the next token. Never fails and always consumes at least one character (until the end).
    ///
    /// Whitespace and comments produce no tokens. When they contain a newline, the returned token has
    /// `nl_before` set. A lexical error is recorded (see [`Lexer::take_faults`]) and an
    /// [`TokenKind::Invalid`] token is returned in its place, so the stream stays continuous.
    pub fn next<F: From<TokenFault>>(
        &mut self,
        str_factory: &mut SharedStrFactory,
        faults: &mut Vec<F>,
    ) -> Token {
        if !self.checked_utf8 {
            self.checked_utf8 = true;
            if let Some(fault) = self.check_utf8() {
                faults.push(fault.into());
            }
        }

        self.next_token(str_factory, faults)
    }

    /// The whole file must be UTF-8; the fault points at the first bad byte.
    fn check_utf8(&self) -> Option<TokenFault> {
        let error = str::from_utf8(self.source).err()?;
        let valid = &self.source[..error.valid_up_to()];
        let line = valid.iter().filter(|byte| **byte == b'\n').count() + 1;
        let line_start = valid
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |at| at + 1);
        let offset = String::from_utf8_lossy(&valid[line_start..])
            .chars()
            .count();
        let start = SpanLine {
            line: line as _,
            offset: offset as _,
        };
        let span = Span {
            start,
            path: self.file,
            end: SpanLine {
                line: start.line,
                offset: start.offset + 1,
            },
        };
        Some(TokenFault::new_error(TokenFaultKind::InvalidUtf8, span))
    }

    fn next_token(
        &mut self,
        str_factory: &mut SharedStrFactory,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> Token {
        if self.next_char(faults).is_none() {
            return self.new_endfile();
        }

        let (newline, end_of_file) = self.skip_trivia(faults);
        self.in_text = false;
        if end_of_file {
            let mut token = self.new_endfile();
            token.nl_before = newline;
            return token;
        }

        let start = self.current_start();
        let first = self.current;
        self.in_text = self.current == '\'' || self.current == '/' || self.string_start().is_some();
        let mut token = match self.lex_token(str_factory, faults) {
            Ok(token) => token,
            Err(fault) => {
                faults.push(fault.into());
                self.new_token(TokenKind::Invalid(first), start)
            }
        };

        self.in_text = false;
        token.nl_before = newline;
        token
    }

    /// Lexes one token starting at `self.current` (never whitespace or a comment).
    fn lex_token(
        &mut self,
        str_factory: &mut SharedStrFactory,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Token> {
        let start_position = self.current_start();
        let start_offset = self.offset - self.current.len_utf8();

        if let Some(string) = self.string_start() {
            return self.parse_string(string, str_factory, faults);
        }

        match self.current {
            '\'' => return self.parse_quote(str_factory, faults),
            '/' if self.at_doc_comment() => return self.parse_doc_comment(str_factory, faults),
            ch if is_ident_letter(ch) => return self.parse_raw_ident(str_factory, faults),
            _ if self.is_number() => return self.parse_number(faults),
            ch if ch.is_alphabetic() => {
                return Err(self.non_ascii_identifier(ch, start_position, faults));
            }
            _ => (),
        }

        if let Some(symbol) = self.parse_symbol(faults) {
            return Ok(symbol);
        }

        let end_offset = self.offset;
        let raw_token = self
            .get_sub_str(&self.source[start_offset..end_offset], start_position)?
            .to_string()
            .into_boxed_str();

        Err(self.new_error(TokenFaultKind::InvalidToken(raw_token), start_position))
    }

    /// Consumes the rest of an identifier that starts with a non-ASCII letter and reports it.
    fn non_ascii_identifier(
        &mut self,
        first: char,
        start: SpanLine,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenFault {
        while self
            .peek_char()
            .is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
        {
            self.next_char(faults);
        }

        self.new_error(TokenFaultKind::NonAsciiIdentifier(first), start)
    }

    /// `///` (not `////`) or `//!` at `self.current`.
    fn at_doc_comment(&self) -> bool {
        if self.current != '/' || self.peek_char() != Some('/') {
            return false;
        }

        match self.peek_multiple_char(2) {
            Some('!') => true,
            Some('/') => self.peek_multiple_char(3) != Some('/'),
            _ => false,
        }
    }

    /// Lexes a doc comment line; the text is what follows the marker.
    fn parse_doc_comment(
        &mut self,
        str_factory: &mut SharedStrFactory,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Token> {
        let start_position = self.current_start();
        self.next_char(faults); // second `/`
        let kind = if self.next_char(faults) == Some('!') {
            DocKind::Inner
        } else {
            DocKind::Node
        };

        let text_start = self.offset;
        while self.peek_char().is_some_and(|ch| !is_end_line(ch)) {
            self.next_char(faults);
        }

        let text = self.get_sub_str(&self.source[text_start..self.offset], start_position)?;
        let doc = DocComment {
            kind,
            text: str_factory.get_shared_str(text),
        };
        Ok(self.new_token(TokenKind::DocComment(doc), start_position))
    }

    fn get_sub_str<'a>(&self, sub: &'a [u8], span: SpanLine) -> TokenResult<&'a str> {
        str::from_utf8(sub).map_err(|err| self.new_error(TokenFaultKind::from(err), span))
    }

    fn parse_raw_ident(
        &mut self,
        str_factory: &mut SharedStrFactory,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Token> {
        let start_position = self.current_start();
        let raw_token = self.raw_token(faults)?;
        if let Ok(keyword) = Keyword::from_str(raw_token) {
            return Ok(self.new_token(TokenKind::Keyword(keyword), start_position));
        }

        if let Ok(ty) = InternalType::from_str(raw_token) {
            return Ok(self.new_token(TokenKind::InternalType(ty), start_position));
        }

        let span = self.new_span(start_position);
        let ident = Ident::new(str_factory, raw_token, span);

        Ok(self.new_token(TokenKind::Ident(ident), start_position))
    }

    fn raw_token(&mut self, faults: &mut Vec<impl From<TokenFault>>) -> TokenResult<&'src str> {
        let start_position = self.current_start();
        let start = self.offset - self.current.len_utf8();
        // `peek_char` is `None` at the end and at an invalid byte (already a fault): both end the word
        while let Some(ch) = self.peek_char() {
            if !is_ident_letter(ch) && !is_digit(ch) {
                break;
            }

            self.next_char(faults);
        }

        let end = self.offset;

        self.get_sub_str(&self.source[start..end], start_position)
    }

    /// Skips whitespace and comments, starting at `self.current`.
    ///
    /// Returns `(saw_newline, reached_end_of_file)`. When the end of the file was not reached, `self.current`
    /// is the first character of the next token. A `/* */` comment that contains a newline counts as a newline;
    /// an unterminated block comment is a fault, `UnterminatedComment`, and ends the file.
    fn skip_trivia(&mut self, faults: &mut Vec<impl From<TokenFault>>) -> (bool, bool) {
        let mut newline = false;
        loop {
            if self.track_newline(faults) {
                newline = true;
            } else if self.current == '/' && self.peek_char() == Some('/') && !self.at_doc_comment()
            {
                self.in_text = true;
                // stop in front of the newline so the next iteration records it
                while self.peek_char().is_some_and(|ch| !is_end_line(ch)) {
                    self.next_char(faults);
                }
            } else if self.current == '/' && self.peek_char() == Some('*') {
                // block comments nest: `/* a /* b */ c */`
                self.in_text = true;
                let opening = self.current_start();
                self.next_char(faults); // `*`
                let mut depth = 1;
                while depth > 0 {
                    let Some(ch) = self.next_char(faults) else {
                        // GRAMMAR 1 (O144): reported at the `/*`; the comment runs to the end of the file
                        let fault = self.new_error(ParseError::UnterminatedComment, opening);
                        faults.push(fault.into());
                        return (newline, true);
                    };

                    if self.track_newline(faults) {
                        newline = true;
                    }

                    match (ch, self.peek_char()) {
                        ('*', Some('/')) => {
                            self.next_char(faults);
                            depth -= 1;
                        }
                        ('/', Some('*')) => {
                            self.next_char(faults);
                            depth += 1;
                        }
                        _ => (),
                    }
                }
            } else if !self.current.is_whitespace() {
                return (newline, false);
            }

            self.in_text = false;

            if self.next_char(faults).is_none() {
                return (newline, true);
            }
        }
    }

    /// If `self.current` is a line break, advances the line counter and returns `true`.
    ///
    /// `\r\n` counts as one line: the `\r` is a break but only the `\n` advances the line.
    fn track_newline(&mut self, faults: &mut Vec<impl From<TokenFault>>) -> bool {
        match self.current {
            '\n' => {
                self.span_line.line += 1;
                self.span_line.offset = 0;
                true
            }
            '\r' => {
                if self.peek_char() != Some('\n') {
                    self.report(TokenFaultKind::BareCarriageReturn, FaultMode::Error, faults);
                    self.span_line.line += 1;
                    self.span_line.offset = 0;
                }
                true
            }
            _ => false,
        }
    }

    fn is_number(&self) -> bool {
        is_digit(self.current)
    }

    fn peek_multiple_char(&self, n: usize) -> Option<char> {
        let mut ch = self.current;
        let mut offset = self.offset;
        for _ in 0..n {
            let (peek, size) = char_at(self.source, offset)?;
            ch = peek;
            offset += size;
        }

        Some(ch)
    }

    #[inline]
    fn current_start(&self) -> SpanLine {
        SpanLine {
            line: self.span_line.line,
            offset: self.span_line.offset.saturating_sub(1),
        }
    }

    #[inline]
    fn peek_char(&self) -> Option<char> {
        char_at(self.source, self.offset).map(|(ch, _)| ch)
    }

    #[inline]
    fn next_char(&mut self, faults: &mut Vec<impl From<TokenFault>>) -> Option<char> {
        let (ch, size) = char_at(self.source, self.offset)?;
        self.current = ch;
        self.offset += size;
        self.span_line.offset += 1;
        self.check_character(ch, faults);
        Some(ch)
    }

    /// [`Self::next_char`], and a line break that it read counts as one. Where a literal can hold any
    /// character, including the break that the literal then does not end at.
    fn next_char_tracked(&mut self, faults: &mut Vec<impl From<TokenFault>>) -> Option<char> {
        let ch = self.next_char(faults)?;
        self.track_newline(faults);
        Some(ch)
    }

    /// Records NUL and bidirectional control characters (once per source position).
    fn check_character(&mut self, ch: char, faults: &mut Vec<impl From<TokenFault>>) {
        if ch == '\0' {
            self.report(TokenFaultKind::NulInSource, FaultMode::Error, faults);
        } else if is_bidi_control(ch) {
            let mode = if self.in_text {
                FaultMode::Warning
            } else {
                FaultMode::Error
            };
            self.report(TokenFaultKind::BidiControl(u32::from(ch)), mode, faults);
        }
    }

    /// Queues a fault at `self.current`, unless that position was already reported before a rewind.
    fn report(
        &mut self,
        kind: TokenFaultKind,
        mode: FaultMode,
        faults: &mut Vec<impl From<TokenFault>>,
    ) {
        if self.offset <= self.reported_until {
            return;
        }

        self.reported_until = self.offset;
        let span = self.new_span(self.current_start());
        faults.push(TokenFault::new_fault(kind, span, mode).into());
    }

    #[inline]
    fn new_endfile(&self) -> Token {
        self.new_token(TokenKind::EndFile, self.current_start())
    }

    #[inline]
    fn new_token(&self, kind: TokenKind, start: SpanLine) -> Token {
        Token {
            kind,
            span: self.new_span(start),
            nl_before: false,
        }
    }

    #[inline]
    fn new_error(&self, kind: impl Into<TokenFaultKind>, start: SpanLine) -> TokenFault {
        TokenFault::new_error(kind.into(), self.new_span(start))
    }

    #[inline]
    fn new_span(&self, start: SpanLine) -> Span {
        Span {
            start,
            path: self.file,
            end: self.span_line,
        }
    }
}

#[inline]
pub(super) fn is_digit(ch: char) -> bool {
    ch.is_ascii_digit()
}

#[inline]
fn is_ident_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_bidi_control(ch: char) -> bool {
    matches!(ch, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

#[inline]
fn is_end_line(ch: char) -> bool {
    ch == '\r' || ch == '\n'
}

#[inline]
fn char_at(bytes: &[u8], index: usize) -> Option<(char, usize)> {
    let b = bytes.get(index)?;

    let (ch, len) = if *b < 0x80 {
        (*b as char, 1)
    } else if b & 0xE0 == 0xC0 {
        let b2 = bytes.get(index + 1)?;
        if b2 & 0xC0 != 0x80 {
            return None;
        }
        let c = ((*b & 0x1F) as u32) << 6 | (*b2 & 0x3F) as u32;
        (char::from_u32(c)?, 2)
    } else if b & 0xF0 == 0xE0 {
        let b2 = bytes.get(index + 1)?;
        let b3 = bytes.get(index + 2)?;
        if b2 & 0xC0 != 0x80 || b3 & 0xC0 != 0x80 {
            return None;
        }
        let c = ((*b & 0x0F) as u32) << 12 | ((*b2 & 0x3F) as u32) << 6 | (*b3 & 0x3F) as u32;
        (char::from_u32(c)?, 3)
    } else if b & 0xF8 == 0xF0 {
        let b2 = bytes.get(index + 1)?;
        let b3 = bytes.get(index + 2)?;
        let b4 = bytes.get(index + 3)?;
        if b2 & 0xC0 != 0x80 || b3 & 0xC0 != 0x80 || b4 & 0xC0 != 0x80 {
            return None;
        }
        let c = ((*b & 0x07) as u32) << 18
            | ((*b2 & 0x3F) as u32) << 12
            | ((*b3 & 0x3F) as u32) << 6
            | (*b4 & 0x3F) as u32;
        (char::from_u32(c)?, 4)
    } else {
        return None;
    };

    Some((ch, len))
}

#[cfg(test)]
mod tests;
