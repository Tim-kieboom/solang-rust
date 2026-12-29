// std.num (docs/PRELUDE.md 4): what the numbers have. The impls are in `impls.sol`.

/// The largest value of a type.
pub trait MaxValue {
    const MAX This
}

/// The smallest value of a type: for a float, the negative of the largest.
pub trait MinValue {
    const MIN This
}

/// Why a text is no number (docs/PRELUDE.md 6.2).
pub enum ParseError(
    Empty,
    InvalidDigit(index uint, found char),
    Overflow,
    Underflow,
    Invalid(&'static str),
)::{
    impl Display {
        fmt(&this, f &mut Formatter&) FmtRes {
            match this {
                .Empty => f.write("cannot parse a value from an empty string"),
                .InvalidDigit(index:, found:) => {
                    f.write("invalid digit '")?
                    f.writeChar(*found)?
                    f.write("' at position ")?
                    index.fmt(f)
                },
                .Overflow => f.write("number too large for the type"),
                .Underflow => f.write("number too small for the type"),
                .Invalid(what) => {
                    f.write("expected ")?
                    f.write(*what)
                },
            }
        }
    }
    impl Error {}
}

import (
        crate.fmt.{Formatter, FmtRes, Display}
        crate.error.Error
)

ParseError::impl AutoCopy {}
