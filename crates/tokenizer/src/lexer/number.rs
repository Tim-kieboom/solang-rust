use crate::{
    error::{ParseError, TokenResult},
    lexer::{Lexer, is_digit},
    token::{Literal, Token, TokenKind, symbol::Symbol},
};

impl<'src> Lexer<'src> {
    pub(super) fn parse_number(&mut self) -> TokenResult<Token> {
        let start_postion = self.span_line;
        let start = self.offset - 1;
        let is_negative = self.current == '-';
        let mut starts_with_dot = self.current == '.';

        if is_negative {
            if self.next_char().is_none() {
                return Ok(self.new_token(TokenKind::Symbol(Symbol::Sub), start_postion));
            }

            starts_with_dot = self.current == '.';
        }

        let mut is_float = starts_with_dot;
        loop {
            let Some(peek) = self.peek_char() else {
                break;
            };

            if is_digit(peek) {
                self.next_char();
                continue;
            }

            if peek != '.' {
                break;
            }

            self.next_char();
            if is_float {
                let kind = ParseError::MoreThenOneDot;
                return Err(self.new_error(kind, start_postion));
            }

            is_float = true;
            let next = self.peek_char();
            if next.is_none_or(|ch| is_digit(ch)) {
                let kind = ParseError::NoDigitAfterDot;
                return Err(self.new_error(kind, start_postion));
            }

            self.next_char();
        }

        let end = if start == self.offset {
            self.offset + 1
        } else {
            self.offset
        };

        let raw_number = str::from_utf8(&self.source[start..end])
            .map_err(|err| self.new_error(err, start_postion))?;

        let value = if is_float {
            let mut float = raw_number
                .parse::<f64>()
                .map_err(|err| ParseError::from(err))
                .map_err(|err| self.new_error(err, start_postion))?;

            if is_negative && starts_with_dot {
                float *= -1.0
            }

            Literal::Float(float)
        } else if is_negative {
            let int = raw_number
                .parse::<i64>()
                .map_err(|err| ParseError::from(err))
                .map_err(|err| self.new_error(err, start_postion))?;

            Literal::Int(int)
        } else {
            let uint = raw_number
                .parse::<u64>()
                .map_err(|err| ParseError::from(err))
                .map_err(|err| self.new_error(err, start_postion))?;

            Literal::Uint(uint)
        };

        Ok(self.new_token(TokenKind::Literal(value), start_postion))
    }
}
