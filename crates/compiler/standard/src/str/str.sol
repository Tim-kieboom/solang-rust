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
        encoded := Utf8.of(ch)
        this.pushStr(encoded.text())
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

/// The UTF-8 bytes of one `char`, kept on the stack. The first byte is the lowest of `word`: every target is
/// little-endian.
pub(crate) struct Utf8(word u32, length uint)::{
    pub(crate) of(ch char) This {
        code := u32.(ch)
        if code < 0x80 {
            This(word: code, length: 1)
        } else if code < 0x800 {
            first := 0xC0 + code / 0x40
            second := 0x80 + code % 0x40
            This(word: first + second * 0x100, length: 2)
        } else if code < 0x10000 {
            first := 0xE0 + code / 0x1000
            second := 0x80 + code / 0x40 % 0x40
            third := 0x80 + code % 0x40
            This(word: first + second * 0x100 + third * 0x10000, length: 3)
        } else {
            first := 0xF0 + code / 0x40000
            second := 0x80 + code / 0x1000 % 0x40
            third := 0x80 + code / 0x40 % 0x40
            fourth := 0x80 + code % 0x40
            This(word: first + second * 0x100 + third * 0x10000 + fourth * 0x1000000, length: 4)
        }
    }

    /// The bytes as text, which borrows this. Until `str.fromUtf8` or the cast of O165 is built, the `&str` is
    /// read from its two parts, the pointer and the length.
    pub(crate) text(&this) &str {
        parts := TextParts(data: Ptr.from(&this.word).cast<u8>(), length: this.length)
        unsafe { Ptr.from(&parts).cast<&str>().read() }
    }
}

struct TextParts(data Ptr<u8>, length uint)
