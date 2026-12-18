use ast::Lifetime;
use tokenizer::token::TokenKind;

use crate::FaultCursor;

pub(crate) fn try_lifetime(cursor: &mut FaultCursor) -> Option<Lifetime> {
    let TokenKind::Lifetime(name) = cursor.kind().clone() else {
        return None;
    };
    cursor.bump();
    Some(Lifetime::new(name))
}
