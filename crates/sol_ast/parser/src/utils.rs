use tokenizer::token::{TokenKind, keyword::Keyword, symbol::Symbol};

pub const OR: TokenKind = TokenKind::Symbol(Symbol::Or);
pub const AS: TokenKind = TokenKind::Keyword(Keyword::As);
pub const IF: TokenKind = TokenKind::Keyword(Keyword::If);
pub const NOT: TokenKind = TokenKind::Symbol(Symbol::Not);
pub const DOT: TokenKind = TokenKind::Symbol(Symbol::Dot);
pub const REF: TokenKind = TokenKind::Symbol(Symbol::And);
pub const IN: TokenKind = TokenKind::Keyword(Keyword::In);
pub const STAR: TokenKind = TokenKind::Symbol(Symbol::Mul);
pub const HASH: TokenKind = TokenKind::Symbol(Symbol::Hash);
pub const FOR: TokenKind = TokenKind::Keyword(Keyword::For);
pub const PUB: TokenKind = TokenKind::Keyword(Keyword::Pub);
pub const MUT: TokenKind = TokenKind::Keyword(Keyword::Mut);
pub const THIS: TokenKind = TokenKind::Keyword(Keyword::This);
pub const ELSE: TokenKind = TokenKind::Keyword(Keyword::Else);
pub const COMMA: TokenKind = TokenKind::Symbol(Symbol::Comma);
pub const COLON: TokenKind = TokenKind::Symbol(Symbol::Colon);
pub const COPY: TokenKind = TokenKind::Keyword(Keyword::Copy);
pub const POINTER: TokenKind = TokenKind::Symbol(Symbol::Mul);
pub const CRATE: TokenKind = TokenKind::Keyword(Keyword::Crate);
pub const LIMIT: TokenKind = TokenKind::Keyword(Keyword::Limit);
pub const MATCH: TokenKind = TokenKind::Keyword(Keyword::Match);
pub const ASSIGN: TokenKind = TokenKind::Symbol(Symbol::Assign);
pub const CONST: TokenKind = TokenKind::Keyword(Keyword::Const);
pub const RETURN: TokenKind = TokenKind::Keyword(Keyword::Return);
pub const IMPORT: TokenKind = TokenKind::Keyword(Keyword::Import);
pub const DECLARE: TokenKind = TokenKind::Symbol(Symbol::Declare);
pub const OPTIONAL: TokenKind = TokenKind::Symbol(Symbol::Question);
pub const ARROW_LEFT: TokenKind = TokenKind::Symbol(Symbol::Lesser);
pub const LAMBDA_ARROW: TokenKind = TokenKind::Symbol(Symbol::Arrow);
pub const ARROW_RIGHT: TokenKind = TokenKind::Symbol(Symbol::Greater);
pub const CURLY_OPEN: TokenKind = TokenKind::Symbol(Symbol::CurlyOpen);
pub const ROUND_OPEN: TokenKind = TokenKind::Symbol(Symbol::RoundOpen);
pub const SEMI_COLON: TokenKind = TokenKind::Symbol(Symbol::SemiColon);
pub const SQUARE_OPEN: TokenKind = TokenKind::Symbol(Symbol::SquareOpen);
pub const CURLY_CLOSE: TokenKind = TokenKind::Symbol(Symbol::CurlyClose);
pub const ROUND_CLOSE: TokenKind = TokenKind::Symbol(Symbol::RoundClose);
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
