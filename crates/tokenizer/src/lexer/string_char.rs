use utils::{collections::shared_str::SharedStrFactory, span::SpanLine};

use crate::{
    error::{ParseError, TokenFault, TokenResult},
    lexer::{Lexer, LexerSnapshot, is_digit, is_ident_letter},
    token::{Ident, Literal, LiteralString, StringKind, Token, TokenKind},
};

/// How a string literal starts: `"`, `b"`, `r#"`, `br"`, `f"` or `fstr"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StringPrefix {
    Plain,
    Bytes,
    Raw,
    RawBytes,
    Format,
    FormatArgs,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct StringStart {
    prefix: StringPrefix,
    /// Characters between the first one and the opening quote (prefix letters and `#`s).
    skip: usize,
    hashes: usize,
}

/// What an escape sequence produced.
/// What an escaped string may hold: text, or bytes (`b".."`: any `\xHH`, ASCII only).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StringMode {
    Text,
    Bytes,
}

pub(super) enum Escape {
    Char(char),
    Byte(u8),
    /// `\` + newline: the line break and the leading whitespace of the next line are dropped.
    Skip,
}

impl<'src> Lexer<'src> {
    /// Recognizes the start of a string literal at `self.current`, without consuming anything.
    pub(super) fn string_start(&self) -> Option<StringStart> {
        let start = self.offset.checked_sub(1)?;
        let rest = self.source.get(start..)?;

        let (prefix, letters) = if rest.starts_with(b"\"") {
            (StringPrefix::Plain, 0)
        } else if rest.starts_with(b"b\"") {
            (StringPrefix::Bytes, 1)
        } else if rest.starts_with(b"fstr\"") {
            (StringPrefix::FormatArgs, 4)
        } else if rest.starts_with(b"f\"") {
            (StringPrefix::Format, 1)
        } else if rest.starts_with(b"br") {
            (StringPrefix::RawBytes, 2)
        } else if rest.starts_with(b"r") {
            (StringPrefix::Raw, 1)
        } else {
            return None;
        };

        let raw = matches!(prefix, StringPrefix::Raw | StringPrefix::RawBytes);
        if !raw {
            return Some(StringStart {
                prefix,
                skip: letters,
                hashes: 0,
            });
        }

        let hashes = rest[letters..]
            .iter()
            .take_while(|byte| **byte == b'#')
            .count();
        if rest.get(letters + hashes) != Some(&b'"') {
            return None;
        }

        Some(StringStart {
            prefix,
            skip: letters + hashes,
            hashes,
        })
    }

    pub(super) fn parse_string(
        &mut self,
        start: StringStart,
        str_factory: &mut SharedStrFactory,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Token> {
        let start_position = self.current_start();
        for _ in 0..start.skip {
            self.next_char(faults);
        }

        // now `self.current` is the opening quote
        let mut recovery = None;
        let literal = match start.prefix {
            StringPrefix::Plain => {
                let text =
                    self.scan_escaped(StringMode::Text, start_position, &mut recovery, faults)?;
                let text = self.utf8_text(text, start_position)?;
                Literal::String(LiteralString::new(str_factory.get_shared_str(&text)))
            }
            StringPrefix::Bytes => {
                let bytes =
                    self.scan_escaped(StringMode::Bytes, start_position, &mut recovery, faults)?;
                Literal::Bytes(bytes.into_boxed_slice())
            }
            StringPrefix::Raw => {
                let bytes = self.scan_raw(start.hashes, start_position, &mut recovery, faults)?;
                let text = self.utf8_text(bytes, start_position)?;
                Literal::String(LiteralString::new(str_factory.get_shared_str(&text)))
            }
            StringPrefix::RawBytes => {
                let bytes = self.scan_raw(start.hashes, start_position, &mut recovery, faults)?;
                if let Some(ch) = bytes.iter().find(|byte| !byte.is_ascii()) {
                    let kind = ParseError::NonAsciiInByteString(char::from(*ch));
                    return Err(self.new_error(kind, start_position));
                }
                Literal::Bytes(bytes.into_boxed_slice())
            }
            StringPrefix::Format | StringPrefix::FormatArgs => {
                let bytes = self.scan_format(start_position, &mut recovery, faults)?;
                let text = self.utf8_text(bytes, start_position)?;
                let kind = match start.prefix {
                    StringPrefix::FormatArgs => StringKind::FormatArgs,
                    _ => StringKind::Format,
                };
                Literal::String(LiteralString {
                    kind,
                    str: str_factory.get_shared_str(&text),
                })
            }
        };

        Ok(self.new_token(TokenKind::Literal(literal), start_position))
    }

    fn utf8_text(&self, bytes: Vec<u8>, start: SpanLine) -> TokenResult<String> {
        String::from_utf8(bytes).map_err(|err| self.new_error(err.utf8_error(), start))
    }

    /// Reads the body of `"..."` (the opening quote is `self.current`), resolving escapes.
    ///
    /// The first bad escape is reported after the closing quote was found, so one bad escape costs one token.
    fn scan_escaped(
        &mut self,
        mode: StringMode,
        start: SpanLine,
        recovery: &mut Option<LexerSnapshot>,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Vec<u8>> {
        let mut out = Vec::new();
        let mut first_error = None;
        loop {
            let Some(ch) = self.next_in_string(recovery, faults) else {
                return Err(self.unterminated(start, recovery));
            };

            let result = match ch {
                '"' => break,
                '\\' => self.parse_escape(mode, faults).map(|escape| match escape {
                    Escape::Char(ch) => push_char(&mut out, ch),
                    Escape::Byte(byte) => out.push(byte),
                    Escape::Skip => (),
                }),
                _ if mode == StringMode::Bytes && !ch.is_ascii() => {
                    Err(self.new_error(ParseError::NonAsciiInByteString(ch), start))
                }
                _ => {
                    push_char(&mut out, ch);
                    Ok(())
                }
            };

            if let Err(err) = result {
                first_error.get_or_insert(err);
            }
        }

        match first_error {
            Some(err) => Err(err),
            None => Ok(out),
        }
    }

    /// Reads `r#"..."#` (the opening quote is `self.current`): no escapes, ends at `"` plus `hashes` `#`s.
    fn scan_raw(
        &mut self,
        hashes: usize,
        start: SpanLine,
        recovery: &mut Option<LexerSnapshot>,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Vec<u8>> {
        let body_start = self.offset;
        loop {
            let Some(ch) = self.next_in_string(recovery, faults) else {
                return Err(self.unterminated(start, recovery));
            };

            if ch == '"' && (1..=hashes).all(|ahead| self.peek_multiple_char(ahead) == Some('#')) {
                let body_end = self.offset - 1;
                for _ in 0..hashes {
                    self.next_char(faults);
                }
                return Ok(self.source[body_start..body_end].to_vec());
            }
        }
    }

    /// Reads `f".."` / `fstr".."` (the opening quote is `self.current`) and returns the raw body.
    ///
    /// Inside `{..}` a `"` opens a nested string literal, so the end quote is the first `"` outside braces.
    fn scan_format(
        &mut self,
        start: SpanLine,
        recovery: &mut Option<LexerSnapshot>,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Vec<u8>> {
        let body_start = self.offset;
        let mut depth = 0_usize;
        loop {
            let Some(ch) = self.next_in_string(recovery, faults) else {
                return Err(self.unterminated(start, recovery));
            };

            match ch {
                '"' if depth == 0 => break,
                '"' => self.skip_nested_string(start, recovery, faults)?,
                '\\' => {
                    self.next_in_string(recovery, faults);
                }
                '{' if depth == 0 && self.peek_char() == Some('{') => {
                    self.next_in_string(recovery, faults);
                }
                '{' => depth += 1,
                '}' if depth > 0 => depth -= 1,
                '}' if self.peek_char() == Some('}') => {
                    self.next_in_string(recovery, faults);
                }
                _ => (),
            }
        }

        Ok(self.source[body_start..self.offset - 1].to_vec())
    }

    /// Skips a string literal that sits inside a `{..}` placeholder, after its opening quote.
    fn skip_nested_string(
        &mut self,
        start: SpanLine,
        recovery: &mut Option<LexerSnapshot>,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<()> {
        loop {
            match self.next_in_string(recovery, faults) {
                Some('"') => return Ok(()),
                Some('\\') => {
                    self.next_in_string(recovery, faults);
                }
                Some(_) => (),
                None => return Err(self.unterminated(start, recovery)),
            }
        }
    }

    /// Consumes one character of a string body and keeps the line counter right.
    ///
    /// The first line break followed by a non-blank line is remembered: an unterminated string rewinds
    /// there (see [`Lexer::unterminated`]).
    fn next_in_string(
        &mut self,
        recovery: &mut Option<LexerSnapshot>,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> Option<char> {
        let ch = self.next_char(faults)?;
        if self.track_newline(faults)
            && recovery.is_none()
            && self.peek_char().is_some_and(|next| !next.is_whitespace())
        {
            *recovery = Some(self.save_snapshot());
        }

        Some(ch)
    }

    /// The fault for a string that reached the end of the file.
    ///
    /// Lexing resumes at the first later line that starts in column 0, so one missing quote does not
    /// swallow the rest of the file.
    fn unterminated(
        &mut self,
        start: SpanLine,
        recovery: &mut Option<LexerSnapshot>,
    ) -> TokenFault {
        if let Some(snapshot) = recovery.take() {
            self.load_snapshot(snapshot);
        }

        self.new_error(ParseError::UnterminatedString, start)
    }

    /// `'a'` is a char, `'a` and `'static` are lifetimes (an identifier not closed by a second `'`).
    pub(super) fn parse_quote(
        &mut self,
        str_factory: &mut SharedStrFactory,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Token> {
        let length = self.identifier_length_after_quote();
        let closed = self.peek_multiple_char(length + 1) == Some('\'');
        if length == 0 || closed {
            return self.parse_char(faults);
        }

        let start_position = self.current_start();
        let name_start = self.offset;
        for _ in 0..length {
            self.next_char(faults);
        }

        let name = str::from_utf8(&self.source[name_start..self.offset])
            .map_err(|err| self.new_error(err, start_position))?;
        let span = self.new_span(start_position);
        let ident = Ident::new(str_factory, name, span);
        Ok(self.new_token(TokenKind::Lifetime(ident), start_position))
    }

    /// Number of identifier characters right after the `'` at `self.current`.
    fn identifier_length_after_quote(&self) -> usize {
        let mut length = 0;
        while let Some(ch) = self.peek_multiple_char(length + 1) {
            let allowed = if length == 0 {
                is_ident_letter(ch)
            } else {
                is_ident_letter(ch) || is_digit(ch)
            };
            if !allowed {
                break;
            }
            length += 1;
        }

        length
    }

    pub(super) fn parse_char(
        &mut self,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Token> {
        let start_position = self.current_start();

        let Some(ch) = self.next_char_tracked(faults) else {
            return Err(self.new_error(ParseError::UnterminatedChar, start_position));
        };

        let value = if ch == '\\' {
            match self.parse_escape(StringMode::Text, faults)? {
                Escape::Char(value) => value,
                Escape::Byte(_) | Escape::Skip => {
                    return Err(self.new_error(ParseError::UnterminatedChar, start_position));
                }
            }
        } else {
            ch
        };

        if self.next_char_tracked(faults) != Some('\'') {
            return Err(self.new_error(ParseError::UnterminatedChar, start_position));
        }

        let kind = TokenKind::Literal(Literal::Char(value));
        Ok(self.new_token(kind, start_position))
    }

    /// After a `\`. `\xHH` above `\x7F` is only a byte in a byte string (`StringMode::Bytes`).
    pub(super) fn parse_escape(
        &mut self,
        mode: StringMode,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Escape> {
        let start_position = self.current_start();
        let Some(ch) = self.next_char(faults) else {
            return Err(self.new_error(ParseError::UnterminatedString, start_position));
        };

        let simple = match ch {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            '0' => '\0',
            '\\' => '\\',
            '\'' => '\'',
            '"' => '"',
            'x' => return self.parse_hex_escape(mode, start_position, faults),
            'u' => return self.parse_unicode_escape(start_position, faults),
            '\n' | '\r' => return Ok(self.skip_line_continuation(ch, faults)),
            _ => return Err(self.new_error(ParseError::UnknownEscapeInString(ch), start_position)),
        };

        Ok(Escape::Char(simple))
    }

    /// `\` at the end of a line: drops the line break and the indentation of the next line.
    fn skip_line_continuation(
        &mut self,
        first: char,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> Escape {
        self.track_newline(faults);
        if first == '\r' && self.peek_char() == Some('\n') {
            self.next_char(faults);
            self.track_newline(faults);
        }

        while self.peek_char().is_some_and(char::is_whitespace) {
            self.next_char(faults);
            self.track_newline(faults);
        }

        Escape::Skip
    }

    fn parse_hex_escape(
        &mut self,
        mode: StringMode,
        start_position: SpanLine,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Escape> {
        let mut value = 0_u32;
        for _ in 0..2 {
            // the closing quote is not a digit and not part of the escape: it still ends the string
            if self.peek_char() == Some('"') {
                return Err(self.new_error(ParseError::UnexpectedEndEscapeInString, start_position));
            }

            let Some(ch) = self.next_char_tracked(faults) else {
                return Err(self.new_error(ParseError::UnexpectedEndEscapeInString, start_position));
            };

            let Some(digit) = ch.to_digit(16) else {
                return Err(self.new_error(ParseError::UnknownEscapeInString(ch), start_position));
            };

            value = value << 4 | digit;
        }

        match (mode, u8::try_from(value)) {
            (StringMode::Bytes, Ok(byte)) => Ok(Escape::Byte(byte)),
            (StringMode::Text, Ok(byte)) if byte.is_ascii() => Ok(Escape::Char(char::from(byte))),
            _ => Err(self.new_error(ParseError::HexEscapeOutOfRange(value), start_position)),
        }
    }

    /// `\u{1F600}`: 1 to 6 hex digits in braces.
    fn parse_unicode_escape(
        &mut self,
        start_position: SpanLine,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Escape> {
        let bad = |lexer: &Self| lexer.new_error(ParseError::BadUnicodeEscape, start_position);
        if self.peek_char() != Some('{') {
            return Err(bad(self));
        }
        self.next_char(faults);

        let mut value = 0_u32;
        let mut digits = 0;
        loop {
            let Some(ch) = self.next_char_tracked(faults) else {
                return Err(bad(self));
            };

            if ch == '}' {
                break;
            }

            let Some(digit) = ch.to_digit(16) else {
                return Err(bad(self));
            };

            digits += 1;
            if digits > 6 {
                return Err(bad(self));
            }
            value = value << 4 | digit;
        }

        match (digits, char::from_u32(value)) {
            (1..=6, Some(ch)) => Ok(Escape::Char(ch)),
            _ => Err(bad(self)),
        }
    }
}

pub(super) fn push_char(out: &mut Vec<u8>, ch: char) {
    let mut buffer = [0_u8; 4];
    out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
}
