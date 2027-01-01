// The tokens of calc.
//
// `Token&` is a view type (GRAMMAR 3.1): an identifier borrows its text from the source, so the enum
// is declared with `&` and every use writes `Token&`. No lifetime is ever named here.

import std.fmt.FmtRes


pub enum Symbol as &str (           // `as &str` is `as &'static str`: enum values are constants (O134)
    Plus = "+",
    Minus = "-",
    Star = "*",
    Slash = "/",
    Caret = "^",
    LParen = "(",
    RParen = ")",
    Assign = "=",
    Comma = ",",
)::impl AutoClone {}

pub enum Token&(
    Num(f64),
    Ident(&str),                    // the view's one lifetime: the name points into the source
    Symbol(Symbol),
    Let,
    Newline,
)::impl AutoClone {}

// A byte range in the source.
pub struct Span(
    pub start uint,
    pub end uint,
)::impl AutoClone {}

// A token and where it was found. It holds a `Token&`, so it is a view type too.
pub struct Spanned&(
    pub token Token&, 
    pub at Span,
)::impl AutoClone {}

pub enum LexFault(
    UnknownChar(at uint, found char),
    BadNumber(at uint),
)

LexFault::{
    message(&this) str => match this {
        .UnknownChar(at:, found:) => f"unknown character '{found}' at byte {at}",
        .BadNumber(at:) => f"bad number at byte {at}",
    }

    impl Display fmt(&this, f &mut Formatter&) FmtRes => f.pad(&this.message())      // compact impl: one required method
}
