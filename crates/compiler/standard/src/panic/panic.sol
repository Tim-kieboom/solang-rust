// std.panic (docs/PRELUDE.md 8): panics and asserts.
// The bodies are placeholders: the compiler or the runtime provides these functions.

pub panic(message impl Display) never => for {}

pub unreachable() never => panic("unreachable")

/// Marks unfinished code: panics when it is reached. A release build with a call left in it is the fault
/// `TodoInRelease` (docs/PRELUDE.md 3).
pub todo(message impl Display = "") never => panic(message)

pub assert(condition bool) => todo()

pub assertEq<T: PartialEq + Debug>(left T, right T) => todo()

pub assertNe<T: PartialEq + Debug>(left T, right T) => todo()

pub debugAssert(condition bool) => todo()

pub debugAssertEq<T: PartialEq + Debug>(left T, right T) => todo()

pub debugAssertNe<T: PartialEq + Debug>(left T, right T) => todo()
