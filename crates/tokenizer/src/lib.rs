use crate::{
    error::TokenFault,
    token::{Token, TokenKind},
};
use utils::{collections::shared_str::SharedStrFactory, span::FileId};
mod buffer;
mod cursor;
pub mod error;
mod lexer;
pub use cursor::Cursor;
use lexer::Lexer;
pub use lexer::format::{FormatPiece, Hole};
pub mod token;
pub mod visualize;

/// Every token of a file, without the final `EndFile`. A lexical error is a fault in `faults` and an
/// [`TokenKind::Invalid`] token in the list, so the list is continuous.
pub fn tokens<F: From<TokenFault>>(
    source: &[u8],
    file: FileId,
    factory: &mut SharedStrFactory,
    faults: &mut Vec<F>,
) -> Box<[Token]> {
    let mut lexer = Lexer::new(source, file);
    let mut list = vec![];
    loop {
        let token = lexer.next(factory, faults);
        if token.kind == TokenKind::EndFile {
            return list.into();
        }

        list.push(token);
    }
}

#[cfg(test)]
mod tests;
