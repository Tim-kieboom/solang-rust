use crate::{error::TokenFault, token::TokenKind, tokens};
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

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
