// the `Display` and `Debug` of the primitives; `&T` is `Display` when `T` is. The floats come later.

import crate.ptr.Ptr
import crate.fmt.FmtRes
import crate.collections.DynArray

str::impl Display {
    fmt(&this, f &mut Formatter&) FmtRes => f.write(this)
}

bool::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => f.write(if *this { "true" } else { "false" })
    impl Debug debug(&this, f &mut Formatter&) FmtRes => f.write(if *this { "true" } else { "false" })
}

char::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => f.writeChar(*this)

    // quoted, with what would end the quote or the line escaped
    impl Debug debug(&this, f &mut Formatter&) FmtRes {
        f.writeChar('\'')?
        match *this {
            '\0' => f.write("\\0")?,
            '\t' => f.write("\\t")?,
            '\n' => f.write("\\n")?,
            '\r' => f.write("\\r")?,
            '\'' => f.write("\\'")?,
            '\\' => f.write("\\\\")?,
            other => f.writeChar(other)?,
        }
        f.writeChar('\'')
    }
}

int::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
}

i8::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
}

i16::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
}

i32::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
}

i64::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.(*this))
}

i128::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeSigned(f, *this)
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeSigned(f, *this)
}

uint::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
}

u8::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
}

u16::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
}

u32::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
}

u64::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, u128.(*this))
}

u128::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, *this)
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeUnsigned(f, *this)
}

///!!warning!! dummy impl for now 
f32::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.lossy(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.lossy(*this))
}
///!!warning!! dummy impl for now 
f64::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.lossy(*this))
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeSigned(f, i128.lossy(*this))
}

// quoted, with what would end the quote or the line escaped
str::impl Debug {
    debug(&this, f &mut Formatter&) FmtRes {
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

<T: Debug, const N uint> [N]T::impl Debug {
    debug(&this, f &mut Formatter&) FmtRes {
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

DynArray<T>::impl Debug where T: Debug {
    debug(&this, f &mut Formatter&) FmtRes {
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
    debug(&this, f &mut Formatter&) FmtRes => match this {
        .Some(value) => {
            f.write("Some(")?
            value.debug(f)?
            f.write(")")
        },
        .None => f.write("None"),
    }
}

writeSigned(f &mut Formatter&, value i128) FmtRes {
    if value < 0 {
        f.writeChar('-')?
    }
    writeUnsigned(f, value.unsignedAbs())
}

// the higher digits first, then the last one
writeUnsigned(f &mut Formatter&, value u128) FmtRes {
    if value >= 10 {
        writeUnsigned(f, value / 10)?
    }
    f.writeChar(digit(value % 10))
}

digit(last u128) char => match last {
    1 => '1',
    2 => '2',
    3 => '3',
    4 => '4',
    5 => '5',
    6 => '6',
    7 => '7',
    8 => '8',
    9 => '9',
    _ => '0',
}
