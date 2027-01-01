// std.num (docs/PRELUDE.md 4): what the numbers have. The impls are in `impls.sol`.

/// The largest value of a type.
pub trait MaxValue {
    const MAX This
}

/// The smallest value of a type: for a float, the negative of the largest.
pub trait MinValue {
    const MIN This
}

/// What an operation on integers gave (GRAMMAR 5.15): past `MAX` or below `MIN` it holds the value that wrapping
/// gives.
pub enum Overflowing<T>(
    Ok(T),
    Overflow(T),
    Underflow(T),
)::{
    /// The value, or `None` when it left the type.
    pub const ok(this) ?T {
        match this {
            .Ok(value) => Some(value),
            .Overflow(_) => None,
            .Underflow(_) => None,
        }
    }
}

const classified<T>(value T, below bool, above bool) Overflowing<T> {
    if above {
        Overflowing.Overflow(value)
    } else if below {
        Overflowing.Underflow(value)
    } else {
        Overflowing.Ok(value)
    }
}

/// `this` added to `right`. A type writes `overflowingAdd`.
pub trait OverflowingAdd: MaxValue + MinValue {
    const overflowingAdd(this, right This) Overflowing<This>

    /// `None` when the result does not fit.
    const checkedAdd(this, right This) ?This => this.overflowingAdd(right).ok()

    const wrappingAdd(this, right This) This {
        match this.overflowingAdd(right) {
            .Ok(value) => value,
            .Overflow(value) => value,
            .Underflow(value) => value,
        }
    }

    /// `MAX` or `MIN` when the result does not fit.
    const saturatingAdd(this, right This) This {
        match this.overflowingAdd(right) {
            .Ok(value) => value,
            .Overflow(_) => This.MAX,
            .Underflow(_) => This.MIN,
        }
    }
}

/// `this` less `right`. A type writes `overflowingSub`.
pub trait OverflowingSub: MaxValue + MinValue {
    const overflowingSub(this, right This) Overflowing<This>

    /// `None` when the result does not fit.
    const checkedSub(this, right This) ?This => this.overflowingSub(right).ok()

    const wrappingSub(this, right This) This {
        match this.overflowingSub(right) {
            .Ok(value) => value,
            .Overflow(value) => value,
            .Underflow(value) => value,
        }
    }

    /// `MAX` or `MIN` when the result does not fit.
    const saturatingSub(this, right This) This {
        match this.overflowingSub(right) {
            .Ok(value) => value,
            .Overflow(_) => This.MAX,
            .Underflow(_) => This.MIN,
        }
    }
}

/// `this` times `right`. A type writes `overflowingMul`.
pub trait OverflowingMul: MaxValue + MinValue {
    const overflowingMul(this, right This) Overflowing<This>

    /// `None` when the result does not fit.
    const checkedMul(this, right This) ?This => this.overflowingMul(right).ok()

    const wrappingMul(this, right This) This {
        match this.overflowingMul(right) {
            .Ok(value) => value,
            .Overflow(value) => value,
            .Underflow(value) => value,
        }
    }

    /// `MAX` or `MIN` when the result does not fit.
    const saturatingMul(this, right This) This {
        match this.overflowingMul(right) {
            .Ok(value) => value,
            .Overflow(_) => This.MAX,
            .Underflow(_) => This.MIN,
        }
    }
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

ParseError::impl AutoClone {}
