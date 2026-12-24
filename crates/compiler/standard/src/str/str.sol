// std.str (docs/PRELUDE.md 8): text. A stub: the text helpers come when a mock needs them.

/// Owned UTF-8 text (GRAMMAR 3.3).
pub type str := distinct []u8

/// Text being built; `.build()` gives a `str`.
pub type StringBuilder := distinct [dyn]u8
