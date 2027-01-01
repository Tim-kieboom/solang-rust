// The names every sol file sees without an import. Each one is defined in a package of `std`; this is only the
// list of what is re-exported (docs/PRELUDE.md).

pub import (
    crate.mem.{new, sizeOf, drop, forget, replace}
    crate.option.Option
    crate.system.System
    crate.collections.Map
    crate.error.{Res, Error}
    crate.str.{str, StringBuilder}
    crate.marker.{Clone, AutoCopy, Sized}
    crate.io.{print, println, eprintln}
    crate.iter.{Iterator, IntoIterator, Len, Range, RangeInclusive}
    crate.num.{MaxValue, MinValue, ParseError, OverflowingAdd, OverflowingSub, OverflowingMul}
    crate.fmt.{Formatter, FmtError, Sink, Display, Debug}
    crate.cmp.{PartialEq, Eq, PartialOrd, Ord, Hash, min, max}
    crate.ops.{Drop, Add, Sub, Mul, Div, Rem, Pow, BitAnd, BitOr, BitXor, Shl, Shr, Neg, Not}
    crate.ops.{AddAssign, SubAssign, MulAssign, DivAssign, RemAssign, PowAssign, BitAndAssign, BitOrAssign, BitXorAssign, ShlAssign, ShrAssign}
    crate.panic.{constPanic, panic, unreachable, assert, assertEq, assertNe, debugAssert, debugAssertEq, debugAssertNe, todo}
)
