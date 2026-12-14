use utils::span::SpanLine;
use crate::{
    error::{ParseError, TokenResult},
    lexer::{Lexer, is_digit},

    token::{Literal, Token, TokenKind},
};

impl<'src> Lexer<'src> {
    /// Lexes an unsigned number. A `-` is never part of a number: negative literals are built by the parser.
    ///
    /// A `.` belongs to the number only when a digit follows it, so `1..3` is `1` `..` `3`.
    pub(super) fn parse_number(&mut self) -> TokenResult<Token> {
        let start_postion = self.current_start();
        let start = self.offset.saturating_sub(1);

        if self.current == '0' {
            let radix = match self.peek_char() {
                Some('x') => 16,
                Some('b') => 2,
                Some('o') => 8,
                _ => 0,
            };

            if radix != 0 {
                return self.parse_radix_number(radix, start, start_postion);
            }
        }

        let mut is_float = self.current == '.';
        loop {
            let Some(peek) = self.peek_char() else {
                break;
            };

            if is_digit(peek) {
                self.next_char();
                continue;
            }

            // `1_000`: a separator only between digits
            if peek == '_' && self.peek_multiple_char(2).is_some_and(|ch| is_digit(ch) || ch == '_') {
                self.next_char();
                continue;
            }

            if peek != '.' {
                break;
            }

            // `peek` is the dot; only a digit after it makes it part of this number
            if !self.peek_multiple_char(2).is_some_and(is_digit) {
                break;
            }

            self.next_char(); // `.`
            if is_float {
                let kind = ParseError::MoreThenOneDot;
                return Err(self.new_error(kind, start_postion));
            }

            is_float = true;
            self.next_char(); // first digit of the fraction
        }

        // `1e5`, `1.5E-3`: an exponent needs a digit (after an optional sign), else the `e` is not ours
        if matches!(self.peek_char(), Some('e' | 'E')) {
            let after = self.peek_multiple_char(2);
            let signed = matches!(after, Some('+' | '-'));
            let digit_at = if signed { 3 } else { 2 };
            if self.peek_multiple_char(digit_at).is_some_and(is_digit) {
                is_float = true;
                self.next_char(); // `e`
                if signed {
                    self.next_char();
                }

                while self.peek_char().is_some_and(|ch| is_digit(ch) || ch == '_') {
                    self.next_char();
                }
            }
        }

        let end = if start == self.offset {
            self.offset + 1
        } else {
            self.offset
        };

        let raw_number = str::from_utf8(&self.source[start..end])
            .map_err(|err| self.new_error(err, start_postion))?
            .replace('_', "");
        let raw_number = raw_number.as_str();

        let value = if is_float {
            let float = raw_number
                .parse::<f64>()
                .map_err(|err| ParseError::from(err))
                .map_err(|err| self.new_error(err, start_postion))?;

            Literal::Float(float)
        } else {
            let uint = raw_number
                .parse::<u64>()
                .map_err(|err| ParseError::from(err))
                .map_err(|err| self.new_error(err, start_postion))?;

            Literal::Uint(uint)
        };

        Ok(self.new_token(TokenKind::Literal(value), start_postion))
    }

    /// `0x1F`, `0b101`, `0o17`, with `_` separators, at the `0` (the prefix letter is next).
    fn parse_radix_number(
        &mut self,
        radix: u32,
        start: usize,
        start_postion: SpanLine,
    ) -> TokenResult<Token> {
        self.next_char(); // the prefix letter
        let digits_start = self.offset;
        while self
            .peek_char()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            self.next_char();
        }

        let digits = str::from_utf8(&self.source[digits_start..self.offset])
            .map_err(|err| self.new_error(err, start_postion))?
            .replace('_', "");
        let _ = start;
        if digits.is_empty() {
            return Err(self.new_error(ParseError::NoDigitsAfterPrefix, start_postion));
        }

        let uint = u64::from_str_radix(&digits, radix)
            .map_err(|err| self.new_error(ParseError::from(err), start_postion))?;
        Ok(self.new_token(TokenKind::Literal(Literal::Uint(uint)), start_postion))
    }
}
