// `T.parse(text)` of the numbers (docs/PRELUDE.md 4). `f32` comes when something needs it.

import (
        crate.ptr.Ptr
        crate.ffi.CSize
        crate.str.{str, StringBuilder}
)

/// C's `strtod`, which rounds correctly. `end` is a `char **` in C, and zero here.
extern "C" (
    unsafe strtod(text Ptr<u8>, end CSize) f64
)

/// The digits of `text` from `at`, as a number of at most `most`; more is too large, or too small for a `negative` number.
digits(text &str, at uint, most u128, negative bool) Res<u128, ParseError> {
    bytes := <&[..]u8>.(text)
    if at >= bytes.len() {
        return Err(.Invalid("a number"))
    }
    mut number := 0u128
    for index in at..bytes.len() {
        byte := bytes[index]
        if byte < 48 || byte > 57 {
            found := text[index..].chars().next().Some{ it }.else{ '?' }
            return Err(.InvalidDigit(index: index, found: found))
        }
        digit := u128.(byte - 48)
        if number > (most - digit) / 10 {
            return Err(if negative { .Underflow } else { .Overflow })
        }
        number = number * 10 + digit
    }
    Ok(number)
}

unsigned(text &str, max u128) Res<u128, ParseError> {
    if text.len() == 0 {
        return Err(.Empty)
    }
    at := if text.startsWith("+") { 1uint } else { 0 }
    digits(text, at, max, false)
}

signed(text &str, max u128) Res<i128, ParseError> {
    if text.len() == 0 {
        return Err(.Empty)
    }
    if !text.startsWith("-") {
        return Ok(i128.lossy(unsigned(text, max)?))
    }
    // the smallest number has no positive one of its own type
    number := digits(text, 1, max + 1, true)?
    Ok(if number == 0 { 0 } else { -i128.lossy(number - 1) - 1 })
}

/// Where the digits from `at` end.
skipDigits(bytes [&]u8, at uint) uint {
    mut index := at
    for index < bytes.len() && bytes[index] >= 48 && bytes[index] <= 57 {
        index += 1
    }
    index
}

/// Whether the byte at `at` is one of the two.
isEither(bytes [&]u8, at uint, one u8, other u8) bool => at < bytes.len() && (bytes[at] == one || bytes[at] == other)

/// Whether `text` is a number as sol writes one, with a sign: `-2`, `2.5`, `1.5e-3`.
isFloat(text &str) bool {
    bytes := <&[..]u8>.(text)
    mut at := if isEither(bytes, 0, 43, 45) { 1uint } else { 0 }
    mut end := skipDigits(bytes, at)
    if end == at {
        return false
    }
    at = end
    // `.` and digits
    if isEither(bytes, at, 46, 46) {
        end = skipDigits(bytes, at + 1)
        if end == at + 1 {
            return false
        }
        at = end
    }
    // `e` or `E`, a sign and digits
    if isEither(bytes, at, 101, 69) {
        at += 1
        if isEither(bytes, at, 43, 45) {
            at += 1
        }
        end = skipDigits(bytes, at)
        if end == at {
            return false
        }
        at = end
    }
    at == bytes.len()
}

f64::{
    pub parse(text &str) Res<f64, ParseError> {
        if text.len() == 0 {
            return Err(.Empty)
        }
        if !isFloat(text) {
            return Err(.Invalid("a number"))
        }
        // C reads up to a zero byte
        mut ended := StringBuilder.()
        ended.pushStr(text)
        ended.pushByte(0)
        written := str.(ended)
        Ok(unsafe { strtod(Ptr<u8>.(&written), 0) })
    }
}

u8::{
    pub parse(text &str) Res<u8, ParseError> => Ok(u8.lossy(unsigned(text, 255)?))
}

u16::{
    pub parse(text &str) Res<u16, ParseError> => Ok(u16.lossy(unsigned(text, 65535)?))
}

u32::{
    pub parse(text &str) Res<u32, ParseError> => Ok(u32.lossy(unsigned(text, 4294967295)?))
}

u64::{
    pub parse(text &str) Res<u64, ParseError> => Ok(u64.lossy(unsigned(text, 18446744073709551615)?))
}

u128::{
    pub parse(text &str) Res<u128, ParseError> => Ok(u128.lossy(unsigned(text, u128.MAX)?))
}

uint::{
    pub parse(text &str) Res<uint, ParseError> => Ok(uint.lossy(unsigned(text, u128.(uint.MAX))?))
}

i8::{
    pub parse(text &str) Res<i8, ParseError> => Ok(i8.lossy(signed(text, 127)?))
}

i16::{
    pub parse(text &str) Res<i16, ParseError> => Ok(i16.lossy(signed(text, 32767)?))
}

i32::{
    pub parse(text &str) Res<i32, ParseError> => Ok(i32.lossy(signed(text, 2147483647)?))
}

i64::{
    pub parse(text &str) Res<i64, ParseError> => Ok(i64.lossy(signed(text, 9223372036854775807)?))
}

i128::{
    pub parse(text &str) Res<i128, ParseError> => Ok(i128.lossy(signed(text, 170141183460469231731687303715884105727)?))
}

int::{
    pub parse(text &str) Res<int, ParseError> => Ok(int.lossy(signed(text, u128.lossy(int.MAX))?))
}
