// The names every sol file sees without an import. Each one is defined in a package of `std`; this is only the
// list of what is re-exported (docs/PRELUDE.md).

pub import (
    crate.option.Option
    crate.system.System
    crate.collections.Map
    crate.collections.Set
    crate.error.{Res, Error}
    crate.str.{str, StringBuilder}
    crate.io.{print, println, eprintln}
    crate.marker.{Clone, AutoClone, Sized}
    crate.num.{MaxValue, MinValue, ParseError, OverflowingAdd, OverflowingSub, OverflowingMul}
    crate.mem.{new, sizeOf, drop, forget, replace}
    crate.fmt.{Formatter, FmtError, Sink, Display, Debug}
    crate.cmp.{PartialEq, Eq, PartialOrd, Ord, Hash, min, max}
    crate.iter.{Iterator, IntoIterator, Len, Cap, Range, RangeInclusive}
    crate.ops.{Drop, Add, Sub, Mul, Div, Rem, Pow, BitAnd, BitOr, BitXor, Shl, Shr, Neg, Not}
    crate.panic.{constPanic, panic, unreachable, assert, assertEq, assertNe, debugAssert, debugAssertEq, debugAssertNe, todo}
    crate.ops.{AddAssign, SubAssign, MulAssign, DivAssign, RemAssign, PowAssign, BitAndAssign, BitOrAssign, BitXorAssign, ShlAssign, ShrAssign}
)
