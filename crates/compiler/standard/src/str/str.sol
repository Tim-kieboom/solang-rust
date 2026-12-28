// std.str (docs/PRELUDE.md 8): text. A stub: the text helpers come when a mock needs them.

import crate.iter.Len
import crate.ptr.Ptr

/// Owned UTF-8 text (GRAMMAR 3.3).
#[lang(str)]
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
    pub push(&mut this, ch char) {
        code := u32.(ch)
        mut bytes := unsafe { <&mut [dyn]u8>.(this) }
        if code < 0x80 {
            bytes.push(u8.lossy(code))
        } else if code < 0x800 {
            bytes.push(u8.lossy(0xC0 + code / 0x40))
            bytes.push(u8.lossy(0x80 + code % 0x40))
        } else if code < 0x10000 {
            bytes.push(u8.lossy(0xE0 + code / 0x1000))
            bytes.push(u8.lossy(0x80 + code / 0x40 % 0x40))
            bytes.push(u8.lossy(0x80 + code % 0x40))
        } else {
            bytes.push(u8.lossy(0xF0 + code / 0x40000))
            bytes.push(u8.lossy(0x80 + code / 0x1000 % 0x40))
            bytes.push(u8.lossy(0x80 + code / 0x40 % 0x40))
            bytes.push(u8.lossy(0x80 + code % 0x40))
        }
    }

    /// One byte of a longer text that is copied byte by byte: the result is UTF-8 only with all of them.
    pub(crate) pushByte(&mut this, byte u8) {
        mut bytes := unsafe { <&mut [dyn]u8>.(this) }
        bytes.push(byte)
    }

    /// The bytes of UTF-8 text are UTF-8 as they are.
    pub pushStr(&mut this, string &str) {
        source := Ptr<u8>.(string)
        length := <&[..]u8>.(string).len()
        mut bytes := unsafe { <&mut [dyn]u8>.(this) }
        mut index := 0uint
        for index < length {
            bytes.push(unsafe { source.add(index).read() })
            index += 1
        }
    }
}
