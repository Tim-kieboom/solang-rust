mod number;
mod string_char;
mod symbol;

use std::str::FromStr;

use utils::{
    collections::shared_str::SharedStrFactory,
    span::{FileId, Span, SpanLine},
};

use crate::{
    error::{TokenFault, TokenFaultKind, TokenResult},
    token::{Ident, Token, TokenKind, internal_type::InternalType, keyword::Keyword},
};

pub struct LexerSnapshot {
    offset: usize,
    current: char,
    span_line: SpanLine,
}

#[derive(Debug, Clone)]
pub struct Lexer<'src> {
    file: FileId,
    offset: usize,
    current: char,
    source: &'src [u8],
    span_line: SpanLine,
}
impl<'src> Lexer<'src> {
    pub fn new(source: &'src [u8], file: FileId) -> Self {
        Self {
            span_line: SpanLine { line: 1, offset: 0 },
            current: 0 as char,
            offset: 0,
            source,
            file,
        }
    }

    pub fn save_snapshot(&self) -> LexerSnapshot {
        LexerSnapshot {
            offset: self.offset,
            current: self.current,
            span_line: self.span_line,
        }
    }

    pub fn load_snapshot(&mut self, snapshot: LexerSnapshot) {
        self.offset = snapshot.offset;
        self.current = snapshot.current;
        self.span_line = snapshot.span_line;
    }

    pub fn next(&mut self, str_factory: &mut SharedStrFactory) -> TokenResult<Token> {
        if self.next_char().is_none() {
            return Ok(self.new_endfile());
        }

        if let Some(token) = self.skip_whitespace_and_comment() {
            return Ok(token);
        }

        let start_position = self.current_start();
        let start_offset = self.offset - self.current.len_utf8();

        match self.current {
            '\'' => return self.parse_char(),
            '"' => return self.parse_string(str_factory),
            ch if is_ident_letter(ch) => return self.parse_raw_ident(str_factory),
            _ if self.is_number() => return self.parse_number(),
            _ => (),
        }

        if let Some(symbol) = self.parse_symbol() {
            return Ok(symbol);
        }

        let end_offset = self.offset;
        let raw_token = if end_offset == start_offset {
            self.source[self.offset].to_string().into_boxed_str()
        } else {
            self.get_sub_str(&self.source[start_offset..end_offset], start_position)?
                .to_string()
                .into_boxed_str()
        };

        Err(self.new_error(TokenFaultKind::InvalidToken(raw_token), start_position))
    }

    pub fn is_end(&self) -> bool {
        self.offset >= self.source.len()
    }

    fn get_sub_str<'a>(&self, sub: &'a [u8], span: SpanLine) -> TokenResult<&'a str> {
        str::from_utf8(sub).map_err(|err| self.new_error(TokenFaultKind::from(err), span))
    }

    fn parse_raw_ident(&mut self, str_factory: &mut SharedStrFactory) -> TokenResult<Token> {
        let start_position = self.current_start();
        let raw_token = self.raw_token()?;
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

    fn raw_token(&mut self) -> TokenResult<&'src str> {
        let start_position = self.current_start();
        let start = self.offset - self.current.len_utf8();
        while !self.is_end() {
            let ch = self.peek_char().unwrap_or(self.current);
            if !is_ident_letter(ch) && !is_digit(ch) {
                break;
            }

            self.next_char();
        }

        let end = self.offset;

        self.get_sub_str(&self.source[start..end], start_position)
    }

    fn skip_whitespace_and_comment(&mut self) -> Option<Token> {
        if let Some(token) = self.skip_whitespace() {
            return Some(token);
        }

        self.skip_comment()
    }

    fn skip_whitespace(&mut self) -> Option<Token> {
        while self.current.is_whitespace() {
            if let Some(token) = self.try_get_endline() {
                return Some(token);
            }

            if self.next_char().is_none() {
                return Some(self.new_endfile());
            }
        }

        None
    }

    fn try_get_endline(&mut self) -> Option<Token> {
        const NOT_END_LINE: char = 'd';

        if !is_end_line(self.current) {
            return None;
        }

        let peek_is_endln = |this: &Self| {
            let peek = this.peek_char().unwrap_or(NOT_END_LINE);
            is_end_line(peek)
        };

        let start = self.current_start();
        while peek_is_endln(self) {
            self.span_line.line += 1;
            self.span_line.offset = 0;

            let peek = self.peek_char();
            if self.current == '\r' && peek == Some('\n') {
                self.next_char();
                if !peek_is_endln(self) {
                    break;
                }
            }

            if self.next_char().is_none() {
                return Some(self.new_endfile());
            }
        }

        self.span_line.line += 1;
        self.span_line.offset = 0;
        Some(self.new_token(TokenKind::EndLine, start))
    }

    fn skip_comment(&mut self) -> Option<Token> {
        let is_end_comment = |this: &Self| this.current == '*' && this.peek_char() == Some('/');
        let is_line_comment = |this: &Self| this.current == '/' && this.peek_char() == Some('/');
        let is_start_comment = |this: &Self| this.current == '/' && this.peek_char() == Some('*');

        if is_line_comment(self) {
            _ = self.next_char();

            while !is_end_line(self.current) {
                if self.next_char().is_none() {
                    return Some(self.new_endfile());
                }
            }

            return self.try_get_endline();
        }

        if is_start_comment(self) {
            _ = self.next_char();

            while !is_end_comment(self) {
                if self.next_char().is_none() {
                    return Some(self.new_endfile());
                }
            }

            self.next_char();
            self.next_char();
            if let Some(endln) = self.try_get_endline() {
                return Some(endln);
            }

            return self.skip_whitespace();
        }

        None
    }

    fn is_number(&self) -> bool {
        let Some(peek) = self.peek_char() else {
            return is_digit(self.current);
        };

        let is_number_char = |ch, peek| is_digit(ch) || self.is_dot_float(ch, peek);

        is_number_char(self.current, 1) || (self.current == '-' && is_number_char(peek, 2))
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
    fn next_char(&mut self) -> Option<char> {
        let (ch, size) = char_at(self.source, self.offset)?;
        self.current = ch;
        self.offset += size;
        self.span_line.offset += 1;
        Some(ch)
    }

    #[inline]
    fn is_dot_float(&self, ch: char, peek: usize) -> bool {
        let Some(peek) = self.peek_multiple_char(peek) else {
            return false;
        };

        ch == '.' && is_digit(peek)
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
        }
    }

    #[inline]
    fn new_error(&self, kind: impl Into<TokenFaultKind>, start: SpanLine) -> TokenFault {
        TokenFault {
            kind: kind.into(),
            span: self.new_span(start),
            mode: utils::fault::FaultMode::Error,
        }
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
    ch >= '0' && ch <= '9'
}

#[inline]
fn is_ident_letter(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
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
