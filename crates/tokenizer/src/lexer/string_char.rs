use utils::{collections::shared_str::SharedStrFactory, span::SpanLine};

use crate::{
    error::{TokenResult, ParseError},
    lexer::{Lexer, is_digit},
    token::{Literal, LiteralString, Token, TokenKind},
};

impl<'src> Lexer<'src> {
    pub(super) fn parse_string(
        &mut self,
        str_factory: &mut SharedStrFactory,
    ) -> TokenResult<Token> {
        let start_position = self.current_start();
        let mut first_error = None;
        let mut string_builder = String::new();

        loop {
            match self.next_char() {
                Some('"') => break,
                Some('\\') => match self.parse_escape() {
                    Ok(ch) => string_builder.push(ch),
                    Err(err) => {
                        if first_error.is_none() {
                            first_error = Some(err)
                        }
                        continue;
                    }
                },
                Some(ch) => string_builder.push(ch),
                None => return Err(self.new_error(ParseError::UnterminatedString, start_position)),
            }
        }

        if let Some(err) = first_error {
            Err(err)
        } else {
            let shared = str_factory.get_shared_str(&string_builder);
            let value = Literal::String(LiteralString::new(shared));
            Ok(self.new_token(TokenKind::Literal(value), start_position))
        }
    }

    pub(super) fn parse_char(&mut self) -> TokenResult<Token> {
        let start_position = self.current_start();

        let Some(ch) = self.next_char() else {
            return Err(self.new_error(ParseError::UnterminatedChar, start_position));
        };

        let value = if ch == '\\' { self.parse_escape()? } else { ch };
        if self.next_char() != Some('\'') {
            return Err(self.new_error(ParseError::UnterminatedChar, start_position));
        }

        let kind = TokenKind::Literal(Literal::Char(value));
        return Ok(self.new_token(kind, start_position));
    }

    fn parse_escape(&mut self) -> TokenResult<char> {
        let start_position = self.current_start();
        let Some(ch) = self.next_char() else {
            return Err(self.new_error(ParseError::UnterminatedString, start_position));
        };

        Ok(match ch {
            'a' => '\x07',
            'b' => '\x08',
            'f' => '\x0C',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\x0B',
            '\\' => '\\',
            '\'' => '\'',
            '"' => '"',
            'x' => self.parse_hex_escape(2, start_position)?,
            'u' => self.parse_hex_escape(4, start_position)?,
            'U' => self.parse_hex_escape(8, start_position)?,
            _ => return Err(self.new_error(ParseError::UnknownEscapeInString(ch), start_position)),
        })
    }

    fn parse_hex_escape(&mut self, digits: usize, start_position: SpanLine) -> TokenResult<char> {
        let mut hex = 0_u32;
        for _ in 0..digits {
            let Some(ch) = self.next_char() else {
                return Err(self.new_error(ParseError::UnexpectedEndEscapeInString, start_position));
            };

            let d: u8;
            if is_digit(ch) {
                d = ch as u8 - '0' as u8;
            } else if ch >= 'a' && ch <= 'f' {
                d = ch as u8 - 'a' as u8 + 10;
            } else if ch >= 'A' && ch <= 'F' {
                d = ch as u8 - 'A' as u8 + 10;
            } else {
                return Err(self.new_error(ParseError::UnknownEscapeInString(ch), start_position));
            }

            hex = hex << 4 | d as u32;
        }

        let Some(escape) = char::from_u32(hex) else {
            return Err(self.new_error(ParseError::InvalidEscapeInString(hex), start_position));
        };

        Ok(escape)
    }
}
