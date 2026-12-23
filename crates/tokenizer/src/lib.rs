use crate::{
    error::TokenFault,
    token::{Token, TokenKind},
};
use utils::{collections::shared_str::SharedStrFactory, span::FileId};
mod buffer;
mod cursor;
pub mod error;
mod lexer;
pub use buffer::TokenBuffer;
pub use cursor::Cursor;
pub use lexer::Lexer;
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
mod tests {
    use super::*;

    fn kinds(src: &str) -> (Vec<TokenKind>, usize) {
        let mut factory = SharedStrFactory::new();
        let mut faults: Vec<TokenFault> = vec![];
        let list = tokens(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
        (
            list.iter().map(|token| token.kind.clone()).collect(),
            faults.len(),
        )
    }

    #[test]
    fn a_file_is_its_tokens_without_the_end_of_file() {
        let (list, faults) = kinds("a b\nc");
        assert_eq!(list.len(), 3);
        assert_eq!(faults, 0);
    }

    #[test]
    fn a_lexical_error_is_a_fault_and_an_invalid_token() {
        let (list, faults) = kinds("a $ b");
        assert_eq!(faults, 1);
        assert!(
            list.iter()
                .any(|kind| matches!(kind, TokenKind::Invalid(_)))
        );
        assert_eq!(list.len(), 3);
    }
}
