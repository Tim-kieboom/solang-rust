// std.str (docs/PRELUDE.md 8): text. A stub: the text helpers come when a mock needs them.

import crate.iter.Len

/// Owned UTF-8 text (GRAMMAR 3.3).
pub type str := distinct []u8

// `str` is `distinct`, so it has no builtin `len()` of its own (GRAMMAR 2.4)
str::{
    /// The length in bytes.
    pub len(&this) uint => [..]u8.(this).len()
}

str::impl Len {
    len(&this) uint => [..]u8.(this).len()
}

/// Text being built; `.build()` gives a `str`.
pub type StringBuilder := distinct [dyn]u8
