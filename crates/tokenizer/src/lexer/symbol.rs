use std::{str::FromStr, sync::LazyLock};

use crate::{
    error::TokenFault,
    lexer::Lexer,
    token::{Token, TokenKind, symbol::Symbol},
};

/// Longest symbol is in bytes (`<<=`, `>>=`, `...`).
const MAX_SYMBOL_LEN: LazyLock<usize> = LazyLock::new(|| {
    Symbol::STRING_VALUES
        .iter()
        .map(|str| str.as_bytes().len())
        .max()
        .unwrap_or(0)
});

impl<'src> Lexer<'src> {
    /// Parses a symbol starting at `self.current` using longest-match.
    ///
    /// On success the lexer is advanced to the last char of the symbol.
    /// On failure (`None`) the lexer position is left untouched.
    pub(super) fn parse_symbol(
        &mut self,
        faults: &mut Vec<impl From<TokenFault>>,
    ) -> Option<Token> {
        if !self.current.is_ascii() {
            return None;
        }

        let start_position = self.current_start();
        let start = self.offset - 1;

        let max_len = MAX_SYMBOL_LEN.min(self.source.len() - start);
        for len in (1..=max_len).rev() {
            let Ok(raw) = str::from_utf8(&self.source[start..start + len]) else {
                continue;
            };

            let Ok(symbol) = Symbol::from_str(raw) else {
                continue;
            };

            // `current` is already the first char of the symbol
            for _ in 1..len {
                self.next_char(faults);
            }

            return Some(self.new_token(TokenKind::Symbol(symbol), start_position));
        }

        None
    }
}
