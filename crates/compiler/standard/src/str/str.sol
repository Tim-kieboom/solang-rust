// std.str (docs/PRELUDE.md 8): text. A stub: the text helpers come when a mock needs them.

import crate.iter.{Len, Iterator}
import crate.cmp.{Ordering, PartialOrd, Ord}
import crate.ptr.Ptr

/// Owned UTF-8 text (GRAMMAR 3.3).
#[lang(str)]
pub type str := distinct []u8
str::{
    pub This.(value StringBuilder) => This.([]u8.([dyn]u8.(value)))
    
    // `str` is `distinct`, so it has no builtin `len()` of its own (GRAMMAR 2.4)
    impl const Len len(&this) uint => [..]u8.(this).len()

    /// By the bytes, which for UTF-8 is also by the chars; a text comes after what it starts with.
    impl PartialOrd partialCmp(&this, other &str) ?Ordering => Some(compareBytes(this, other))

    impl Ord {}

    /// The text `bytes` hold, which borrows them, or `None` when they are not UTF-8.
    pub fromUtf8(bytes [&]u8) ?&str {
        if !isUtf8(bytes) {
            return None
        }
        // a `&str` is laid out as the slice of its bytes: a pointer and a length
        Some(unsafe { Ptr.from(&bytes).cast<&str>().read() })
    }

    /// `bytes` as an owned text, or `None` when they are not UTF-8.
    pub fromUtf8Owned(bytes [dyn]u8) ?str {
        if !isUtf8(&bytes) {
            return None
        }
        Some(str.([]u8.(bytes)))
    }
    
    pub bytes(&this) [&]u8 => <&[..]u8>.(this)

    pub chars(&this) Chars& => Chars(bytes: <&[..]u8>.(this), at: 0)

    pub(crate) charCount(&this) uint {
        mut chars := this.chars()
        mut count := 0uint
        for chars.next() is Some(_) {
            count += 1
        }
        count
    }

    /// The first `count` chars of this, or all of it when it has fewer.
    pub(crate) firstChars(&this, count uint) &str {
        mut chars := this.chars()
        mut end := 0uint
        for _ in 0..count {
            if chars.next() is None { break }
            end = chars.at
        }
        &this[..end]
    }

    /// The byte at which the first `ch` starts.
    pub find(&this, ch char) ?uint {
        mut chars := this.chars()
        for {
            at := chars.at
            match chars.next() {
                Some(found) => if found == ch { return Some(at) },
                None => return None,
            }
        }
    }

    /// The byte at which the last `ch` starts.
    pub rfind(&this, ch char) ?uint {
        mut chars := this.chars()
        mut last ?uint := None
        for {
            at := chars.at
            match chars.next() {
                Some(found) => if found == ch { last = Some(at) },
                None => return last,
            }
        }
    }

    pub startsWith(&this, prefix &str) bool => prefix.len() <= this.len() && standsAt(this, prefix, 0)

    pub endsWith(&this, suffix &str) bool => suffix.len() <= this.len() && standsAt(this, suffix, this.len() - suffix.len())

    /// This, `count` times over.
    pub repeat(&this, count uint) str {
        mut built := StringBuilder.()
        for _ in 0..count {
            built.pushStr(this)
        }
        str.(built)
    }
}

/// Whether `bytes` are well-formed UTF-8: no sequence that is cut off, longer than it has to be, a surrogate or
/// above U+10FFFF.
pub isUtf8(bytes [&]u8) bool {
    mut at := 0uint
    for at < bytes.len() {
        first := bytes[at]
        mut low := 0x80u8
        mut high := 0xBFu8
        // how long the sequence is, and for some first bytes what the second may be
        length := match first {
            0u8..=0x7Fu8 => 1uint,
            0xC2u8..=0xDFu8 => 2uint,
            0xE0u8 => {
                low = 0xA0u8
                3uint
            },
            0xEDu8 => {
                high = 0x9Fu8
                3uint
            },
            0xE1u8..=0xEFu8 => 3uint,
            0xF0u8 => {
                low = 0x90u8
                4uint
            },
            0xF4u8 => {
                high = 0x8Fu8
                4uint
            },
            0xF1u8..=0xF3u8 => 4uint,
            _ => return false,
        }
        if at + length > bytes.len() {
            return false
        }
        for next in 1..length {
            byte := bytes[at + next]
            lowest := if next == 1 { low } else { 0x80u8 }
            highest := if next == 1 { high } else { 0xBFu8 }
            if byte < lowest || byte > highest {
                return false
            }
        }
        at += length
    }
    true
}

/// What `.copy` of a text is (GRAMMAR 3.3).
#[lang(copyStr)]
pub copyStr(text &str) str {
    mut built := StringBuilder.()
    built.pushStr(text)
    str.(built)
}

compareBytes(left &str, right &str) Ordering {
    leftBytes := <&[..]u8>.(left)
    rightBytes := <&[..]u8>.(right)
    shorter := if leftBytes.len() < rightBytes.len() { leftBytes.len() } else { rightBytes.len() }
    for index in 0..shorter {
        if leftBytes[index] < rightBytes[index] {
            return .Less
        }
        if leftBytes[index] > rightBytes[index] {
            return .Greater
        }
    }
    if leftBytes.len() < rightBytes.len() {
        .Less
    } else if leftBytes.len() == rightBytes.len() {
        .Equal
    } else {
        .Greater
    }
}

/// Whether the bytes of `part` are those of `text` from `at`, which has room for them.
standsAt(text &str, part &str, at uint) bool {
    bytes := <&[..]u8>.(text)
    wanted := <&[..]u8>.(part)
    for index in 0..wanted.len() {
        if bytes[at + index] != wanted[index] {
            return false
        }
    }
    true
}

/// The `char`s of a text, from the front. `at` is the byte the next one starts at.
pub struct Chars&(bytes [&]u8, at uint)

Chars::impl Iterator {
    type Item := char

    next(&mut this) ?char {
        if this.at >= this.bytes.len() {
            return None
        }
        first := u32.(this.bytes[this.at])
        length := if first < 0x80 { 1uint } else if first < 0xE0 { 2 } else if first < 0xF0 { 3 } else { 4 }
        mut code := if length == 1 { first } else if length == 2 { first - 0xC0 } else if length == 3 { first - 0xE0 } else { first - 0xF0 }
        for index in 1..length {
            code = code * 0x40 + u32.(this.bytes[this.at + index]) - 0x80
        }
        this.at += length
        char.tryFrom(code)
    }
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
    /// The text that was built, as `str.(builder)`.
    pub build(this) str => str.(this)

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

    /// The bytes as text, which borrows this. Until the cast of O165 is built, the `&str` is
    /// read from its two parts, the pointer and the length.
    pub(crate) text(&this) &str {
        parts := TextParts(data: Ptr.from(&this.word).cast<u8>(), length: this.length)
        unsafe { Ptr.from(&parts).cast<&str>().read() }
    }
}

struct TextParts(data Ptr<u8>, length uint)
