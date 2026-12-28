// the `Display` and `Debug` of the primitives; `&T` is `Display` when `T` is. `char` and the floats come later.

import crate.ptr.Ptr
import crate.collections.DynArray

str::impl Display {
    fmt(&this, f &mut Formatter&) Res<none, FmtError> => f.write(this)
}

bool::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => f.write(if *this { "true" } else { "false" })
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => f.write(if *this { "true" } else { "false" })
    }
}

int::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
}

i8::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
}

i16::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
}

i32::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
}

i64::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, i128.(*this))
    }
}

i128::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, *this)
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeSigned(f, *this)
    }
}

uint::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
}

u8::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
}

u16::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
}

u32::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
}

u64::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, u128.(*this))
    }
}

u128::{
    impl Display {
        fmt(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, *this)
    }
    impl Debug {
        debug(&this, f &mut Formatter&) Res<none, FmtError> => writeUnsigned(f, *this)
    }
}

// the digits of `value`, which is never made positive as a whole: the smallest number cannot be
writeSigned(f &mut Formatter&, value i128) Res<none, FmtError> {
    if value < 0 {
        f.write("-")?
    }
    writeSignedDigits(f, value)
}

writeSignedDigits(f &mut Formatter&, value i128) Res<none, FmtError> {
    if value <= -10 || value >= 10 {
        writeSignedDigits(f, value / 10)?
    }
    f.write(signedDigit(value % 10))
}

writeUnsigned(f &mut Formatter&, value u128) Res<none, FmtError> {
    if value >= 10 {
        writeUnsigned(f, value / 10)?
    }
    f.write(unsignedDigit(value % 10))
}

signedDigit(last i128) &'static str => match last {
    -1 | 1 => "1",
    -2 | 2 => "2",
    -3 | 3 => "3",
    -4 | 4 => "4",
    -5 | 5 => "5",
    -6 | 6 => "6",
    -7 | 7 => "7",
    -8 | 8 => "8",
    -9 | 9 => "9",
    _ => "0",
}

unsignedDigit(last u128) &'static str => match last {
    1 => "1",
    2 => "2",
    3 => "3",
    4 => "4",
    5 => "5",
    6 => "6",
    7 => "7",
    8 => "8",
    9 => "9",
    _ => "0",
}

// quoted, with what would end the quote or the line escaped
str::impl Debug {
    debug(&this, f &mut Formatter&) Res<none, FmtError> {
        mut written := StringBuilder.()
        written.push('"')
        source := Ptr<u8>.(this)
        length := this.len()
        mut index := 0uint
        for index < length {
            byte := unsafe { source.add(index).read() }
            match byte {
                0 => written.pushStr("\\0"),
                9 => written.pushStr("\\t"),
                10 => written.pushStr("\\n"),
                13 => written.pushStr("\\r"),
                34 => written.pushStr("\\\""),
                92 => written.pushStr("\\\\"),
                // the other bytes of UTF-8 text stay as they are
                _ => written.pushByte(byte),
            }
            index += 1
        }
        written.push('"')
        text := str.(written)
        outcome := f.write(&text)
        outcome
    }
}

DynArray<T>::impl Debug where T: Debug {
    debug(&this, f &mut Formatter&) Res<none, FmtError> {
        f.write("[")?
        length := this.len()
        mut index := 0uint
        for index < length {
            if index > 0 {
                f.write(", ")?
            }
            this[index].debug(f)?
            index += 1
        }
        f.write("]")
    }
}

Option<T>::impl Debug where T: Debug {
    debug(&this, f &mut Formatter&) Res<none, FmtError> => match this {
        .Some(value) => {
            f.write("Some(")?
            value.debug(f)?
            f.write(")")
        },
        .None => f.write("None"),
    }
}
