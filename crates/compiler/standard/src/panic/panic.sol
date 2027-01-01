// std.panic (docs/PRELUDE.md 8): panics and asserts.
// The bodies are placeholders: the compiler or the runtime provides these functions.

import crate.io.eprintln

/// Starts unwinding: the runtime provides it.
extern "C" (
    solPanic() never
)

/// Writes `message` to the error stream and unwinds, dropping what is owned (GRAMMAR 5.30).
pub const panic(message impl Display) never {
    eprintln(message)
    solPanic()
}

pub const unreachable(message impl Display = "entered unreachable code") never => panic(message)

/// Stops compilation with `message` (GRAMMAR 5.13, the fault `ConstPanic`).
#[lang(constPanic)]
pub const constPanic(message impl Display) never => panic(message)

/// Marks unfinished code: panics when it is reached. A release build with a call left in it is the fault
/// `TodoInRelease` (docs/PRELUDE.md 3).
pub const todo(message impl Display = "not yet implemented") never => panic(message)

// TODO: the message of `assert` has no source text of the condition yet (GRAMMAR 5.30).

pub assert(condition bool) {
    if !condition {
        panic("assertion failed")
    }
}

pub assertEq<L: PartialEq<R> + Debug, R: Debug = L>(left L, right R) {
    if !left.eq(&right) {
        panic(f"assertion failed\n  left: {left:?}\n right: {right:?}")
    }
}

pub assertNe<L: PartialEq<R> + Debug, R: Debug = L>(left L, right R) {
    if left.eq(&right) {
        panic(f"assertion failed\n  left: {left:?}\n right: {right:?}")
    }
}

pub debugAssert(condition bool) => todo()

pub debugAssertEq<T: PartialEq + Debug>(left T, right T) => todo()

pub debugAssertNe<T: PartialEq + Debug>(left T, right T) => todo()
