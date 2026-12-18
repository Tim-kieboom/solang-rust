use std::str::FromStr;

use utils::span::SpanLine;

use crate::{
    error::{ParseError, TokenFault, TokenResult},
    lexer::{Lexer, is_digit},
    token::{Literal, NumberValue, SuffixedNumber, Token, TokenKind, internal_type::InternalType},
};

impl<'src> Lexer<'src> {
    /// Lexes an unsigned number. A `-` is never part of a number: negative literals are built by the parser.
    ///
    /// A `.` belongs to the number only when a digit follows it, so `1..3` is `1` `..` `3`.
    pub(super) fn parse_number(
        &mut self,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Token> {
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
                return self.parse_radix_number(radix, start_postion, faults);
            }
        }

        let mut is_float = false;
        loop {
            let Some(peek) = self.peek_char() else {
                break;
            };

            if is_digit(peek) {
                self.next_char(faults);
                continue;
            }

            // `1_000`: a separator only between digits
            if peek == '_'
                && self
                    .peek_multiple_char(2)
                    .is_some_and(|ch| is_digit(ch) || ch == '_')
            {
                self.next_char(faults);
                continue;
            }

            if peek != '.' {
                break;
            }

            // `peek` is the dot; only a digit after it makes it part of this number
            if !self.peek_multiple_char(2).is_some_and(is_digit) {
                break;
            }

            self.next_char(faults); // `.`
            if is_float {
                let kind = ParseError::MoreThenOneDot;
                return Err(self.new_error(kind, start_postion));
            }

            is_float = true;
            self.next_char(faults); // first digit of the fraction
        }

        // `1e5`, `1.5E-3`: an exponent needs a digit (after an optional sign), else the `e` is not ours
        if matches!(self.peek_char(), Some('e' | 'E')) {
            let after = self.peek_multiple_char(2);
            let signed = matches!(after, Some('+' | '-'));
            let digit_at = if signed { 3 } else { 2 };
            if self.peek_multiple_char(digit_at).is_some_and(is_digit) {
                is_float = true;
                self.next_char(faults); // `e`
                if signed {
                    self.next_char(faults);
                }

                while self.peek_char().is_some_and(|ch| is_digit(ch) || ch == '_') {
                    self.next_char(faults);
                }
            }
        }

        let digits_end = self.offset;
        let suffix = self.parse_suffix(start_postion, faults)?;

        let raw_number = str::from_utf8(&self.source[start..digits_end])
            .map_err(|err| self.new_error(err, start_postion))?
            .replace('_', "");
        let raw_number = raw_number.as_str();

        let value = if is_float {
            let float = raw_number
                .parse::<f64>()
                .map_err(|err| ParseError::from(err))
                .map_err(|err| self.new_error(err, start_postion))?;

            NumberValue::Float(float)
        } else {
            let uint = raw_number
                .parse::<u128>()
                .map_err(|err| ParseError::from(err))
                .map_err(|err| self.new_error(err, start_postion))?;

            NumberValue::Uint(uint)
        };

        self.finish_number(value, suffix, start_postion)
    }

    /// Reads an optional type suffix (`u8`, `f32`, ..) right after the digits, with optional `_` in front.
    fn parse_suffix(
        &mut self,
        start_position: SpanLine,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Option<InternalType>> {
        let mut ahead = 1;
        while self.peek_multiple_char(ahead) == Some('_') {
            ahead += 1;
        }

        let Some(first) = self.peek_multiple_char(ahead) else {
            return Ok(None);
        };

        if !first.is_ascii_alphabetic() {
            return Ok(None);
        }

        for _ in 0..ahead {
            self.next_char(faults);
        }

        let word_start = self.offset - 1;
        while self
            .peek_char()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            self.next_char(faults);
        }

        let word = str::from_utf8(&self.source[word_start..self.offset])
            .map_err(|err| self.new_error(err, start_position))?;

        match InternalType::from_str(word) {
            Ok(suffix) if is_numeric(suffix) => Ok(Some(suffix)),
            _ => Err(self.new_error(ParseError::BadSuffix(word.into()), start_position)),
        }
    }

    fn finish_number(
        &mut self,
        value: NumberValue,
        suffix: Option<InternalType>,
        start_position: SpanLine,
    ) -> TokenResult<Token> {
        let literal = match (value, suffix) {
            (NumberValue::Uint(uint), None) => Literal::Uint(uint),
            (NumberValue::Float(float), None) => Literal::Float(float),
            // the lexer never negates; kept total so the match stays exhaustive
            (NumberValue::Int(int), None) => match i64::try_from(int) {
                Ok(int) => Literal::Int(int),
                Err(err) => {
                    let kind = ParseError::Int(err.to_string().into_boxed_str());
                    return Err(self.new_error(kind, start_position));
                }
            },
            (NumberValue::Float(_), Some(suffix)) if !is_float_type(suffix) => {
                return Err(self.new_error(
                    ParseError::BadSuffix(suffix.as_str().into()),
                    start_position,
                ));
            }
            (value, Some(suffix)) => {
                let value = match (value, is_float_type(suffix)) {
                    (NumberValue::Uint(uint), true) => NumberValue::Float(uint as f64),
                    (value, _) => value,
                };
                Literal::Suffixed(SuffixedNumber { value, suffix })
            }
        };

        Ok(self.new_token(TokenKind::Literal(literal), start_position))
    }

    /// `0x1F`, `0b101`, `0o17`, with `_` separators and an integer suffix (`0xFF_u8`), at the `0`.
    ///
    /// Hex digits win over suffix letters: `0x1f32` is a number, `0x1f_i32` has a suffix.
    fn parse_radix_number(
        &mut self,
        radix: u32,
        start_postion: SpanLine,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> TokenResult<Token> {
        self.next_char(faults); // the prefix letter
        let digits_start = self.offset;
        while self
            .peek_char()
            .is_some_and(|ch| ch.is_digit(radix.max(10)) || ch == '_')
        {
            self.next_char(faults);
        }

        let digits_end = self.offset;
        let digits = str::from_utf8(&self.source[digits_start..digits_end])
            .map_err(|err| self.new_error(err, start_postion))?
            .replace('_', "");
        if digits.is_empty() {
            return Err(self.new_error(ParseError::NoDigitsAfterPrefix, start_postion));
        }

        let uint = u128::from_str_radix(&digits, radix)
            .map_err(|err| self.new_error(ParseError::from(err), start_postion))?;

        let suffix = self.parse_suffix(start_postion, faults)?;
        if suffix.is_some_and(is_float_type) {
            let word = suffix.map(|suffix| suffix.as_str()).unwrap_or_default();
            return Err(self.new_error(ParseError::BadSuffix(word.into()), start_postion));
        }

        self.finish_number(NumberValue::Uint(uint), suffix, start_postion)
    }
}

fn is_float_type(ty: InternalType) -> bool {
    matches!(ty, InternalType::F32 | InternalType::F64)
}

fn is_numeric(ty: InternalType) -> bool {
    !matches!(
        ty,
        InternalType::None | InternalType::Bool | InternalType::Char | InternalType::Never
    )
}
