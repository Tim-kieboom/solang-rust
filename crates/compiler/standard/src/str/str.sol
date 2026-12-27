// std.str (docs/PRELUDE.md 8): text. A stub: the text helpers come when a mock needs them.

import crate.iter.Len

/// Owned UTF-8 text (GRAMMAR 3.3).
pub type str := distinct []u8
str::{
    pub This.(value StringBuilder) => This.([]u8.([dyn]u8.(value)))
    
    // `str` is `distinct`, so it has no builtin `len()` of its own (GRAMMAR 2.4)
    impl const Len len(&this) uint => [..]u8.(this).len()
}

/// Text being built; `.build()` gives a `str`.
pub type StringBuilder := distinct [dyn]u8
StringBuilder::{
    pub This.() => This.([dyn]u8.())
    
    impl const Len len(&this) uint => <&[dyn]u8>.(this).len()
    pub push(&mut this, ch char) => todo("utf8 push")
    pub pushStr(&mut this, string &str) => for ch in string { this.push(ch) }
}