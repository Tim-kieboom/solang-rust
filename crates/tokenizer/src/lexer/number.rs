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

        let mut is_float = self.current == '.';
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

        let end = if start == self.offset {
            self.offset + 1
        } else {
            self.offset
        };

        let raw_number = str::from_utf8(&self.source[start..end])
            .map_err(|err| self.new_error(err, start_postion))?;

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
}
