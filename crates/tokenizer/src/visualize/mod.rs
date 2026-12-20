//! The token stream as text, on the shared writer of `utils::visualize`: one token per line, the token as it is
//! written, and what the lexer knows about it (its span, its class, a line break before it) in the comment.
//!
//! ```text
//! main                                        // 1:1 - 5 identifier
//! (                                           // 1:5 symbol
//! if                                          // 2:1 - 3 keyword (new line)
//! ```

#[cfg(test)]
mod tests;

use utils::visualize::{Visualize, Writer};

use crate::token::{Token, TokenKind};

/// Every token on its own line. A file header is the caller's, the tokens do not know their file name.
pub fn tokens_to_code(tokens: &[Token]) -> String {
    let mut writer = Writer::new();
    for token in tokens {
        token.visualize(&mut writer);
        writer.newline();
    }
    writer.finish()
}

impl Visualize<Writer> for Token {
    fn visualize(&self, writer: &mut Writer) {
        writer.write(&self.kind.to_string());

        let mut comment = format!("{} {}", self.span, class(&self.kind));
        if self.nl_before {
            comment.push_str(" (new line)");
        }
        writer.comment(&comment);
    }
}

/// What kind of token it is, in a word.
fn class(kind: &TokenKind) -> &'static str {
    match kind {
        TokenKind::Invalid(_) => "invalid",
        TokenKind::EndFile => "end-of-file",
        TokenKind::EndLine => "end-of-line",
        TokenKind::Ident(_) => "identifier",
        TokenKind::Symbol(_) => "symbol",
        TokenKind::Keyword(_) => "keyword",
        TokenKind::InternalType(_) => "type",
        TokenKind::Literal(_) => "literal",
        TokenKind::Lifetime(_) => "lifetime",
        TokenKind::DocComment(_) => "doc-comment",
    }
}
