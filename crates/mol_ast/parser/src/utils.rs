use tokenizer::token::{TokenKind, keyword::Keyword, symbol::Symbol};

pub const THIS: TokenKind = TokenKind::Keyword(Keyword::This);
pub const WHERE: TokenKind = TokenKind::Keyword(Keyword::Where);
pub const CRATE: TokenKind = TokenKind::Keyword(Keyword::Crate);
#[allow(unused)]
pub const OR: TokenKind = TokenKind::Symbol(Symbol::Or);
#[allow(unused)]
pub const AS: TokenKind = TokenKind::Keyword(Keyword::As);
#[allow(unused)]
pub const IF: TokenKind = TokenKind::Keyword(Keyword::If);
#[allow(unused)]
pub const NOT: TokenKind = TokenKind::Symbol(Symbol::Not);
pub const DOT: TokenKind = TokenKind::Symbol(Symbol::Dot);
#[allow(unused)]
pub const REF: TokenKind = TokenKind::Symbol(Symbol::And);
#[allow(unused)]
pub const IN: TokenKind = TokenKind::Keyword(Keyword::In);
pub const STAR: TokenKind = TokenKind::Symbol(Symbol::Mul);
pub const HASH: TokenKind = TokenKind::Symbol(Symbol::Hash);
#[allow(unused)]
pub const FOR: TokenKind = TokenKind::Keyword(Keyword::For);
#[allow(unused)]
pub const PUB: TokenKind = TokenKind::Keyword(Keyword::Pub);
#[allow(unused)]
pub const MUT: TokenKind = TokenKind::Keyword(Keyword::Mut);
#[allow(unused)]
pub const ELSE: TokenKind = TokenKind::Keyword(Keyword::Else);
#[allow(unused)]
pub const COMMA: TokenKind = TokenKind::Symbol(Symbol::Comma);
#[allow(unused)]
pub const COLON: TokenKind = TokenKind::Symbol(Symbol::Colon);
#[allow(unused)]
pub const COPY: TokenKind = TokenKind::Keyword(Keyword::Copy);
#[allow(unused)]
pub const POINTER: TokenKind = TokenKind::Symbol(Symbol::Mul);
#[allow(unused)]
pub const MATCH: TokenKind = TokenKind::Keyword(Keyword::Match);
#[allow(unused)]
pub const ASSIGN: TokenKind = TokenKind::Symbol(Symbol::Assign);
#[allow(unused)]
pub const CONST: TokenKind = TokenKind::Keyword(Keyword::Const);
#[allow(unused)]
pub const IMPORT: TokenKind = TokenKind::Keyword(Keyword::Import);
#[allow(unused)]
pub const OPTIONAL: TokenKind = TokenKind::Symbol(Symbol::Question);
pub const CURLY_OPEN: TokenKind = TokenKind::Symbol(Symbol::CurlyOpen);
pub const ROUND_OPEN: TokenKind = TokenKind::Symbol(Symbol::RoundOpen);
pub const ARROW_LEFT: TokenKind = TokenKind::Symbol(Symbol::Lesser);
pub const ARROW_RIGHT: TokenKind = TokenKind::Symbol(Symbol::Greater);
pub const SEMI_COLON: TokenKind = TokenKind::Symbol(Symbol::SemiColon);
pub const DECLARE: TokenKind = TokenKind::Symbol(Symbol::Declare);
#[allow(unused)]
pub const SQUARE_OPEN: TokenKind = TokenKind::Symbol(Symbol::SquareOpen);
pub const CURLY_CLOSE: TokenKind = TokenKind::Symbol(Symbol::CurlyClose);
#[allow(unused)]
pub const ROUND_CLOSE: TokenKind = TokenKind::Symbol(Symbol::RoundClose);
#[allow(unused)]
pub const SQUARE_CLOSE: TokenKind = TokenKind::Symbol(Symbol::SquareClose);
pub const STAMENT_END_TOKENS: &[TokenKind] = &[
    CURLY_CLOSE,
    TokenKind::EndFile,
    TokenKind::EndLine,
    TokenKind::Symbol(Symbol::SemiColon),
];

/// Tokens that end a statement for `skip_till` during error recovery.
/// Excludes `CURLY_CLOSE` so that error recovery never consumes a closing brace.
pub const STAMENT_SKIP_TOKENS: &[TokenKind] = &[
    TokenKind::EndFile,
    TokenKind::EndLine,
    TokenKind::Symbol(Symbol::SemiColon),
];
