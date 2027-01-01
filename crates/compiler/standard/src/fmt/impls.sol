// the `Display` and `Debug` of the primitives; `&T` is `Display` when `T` is. The floats come later.

import (
    crate.ptr.Ptr
    crate.fmt.FmtRes
    crate.collections.DynArray
)

str::impl Display {
    fmt(&this, f &mut Formatter&) FmtRes => f.pad(this)
}

bool::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => f.pad(if *this { "true" } else { "false" })
    impl Debug debug(&this, f &mut Formatter&) FmtRes => f.pad(if *this { "true" } else { "false" })
}

char::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes {
        mut written := StringBuilder.()
        written.push(*this)
        text := str.(written)
        f.pad(&text)
    }

    // quoted, with what would end the quote or the line escaped
    impl Debug debug(&this, f &mut Formatter&) FmtRes {
        mut written := StringBuilder.()
        written.push('\'')
        match *this {
            '\0' => written.pushStr("\\0"),
            '\t' => written.pushStr("\\t"),
            '\n' => written.pushStr("\\n"),
            '\r' => written.pushStr("\\r"),
            '\'' => written.pushStr("\\'"),
            '\\' => written.pushStr("\\\\"),
            other => written.push(other),
        }
        written.push('\'')
        text := str.(written)
        f.pad(&text)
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
///!!warning!! without a precision only the whole part is written, for now
f64::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => writeFloat(f, *this)
    impl Debug debug(&this, f &mut Formatter&) FmtRes => writeFloat(f, *this)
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
        outcome := f.pad(&text)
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

<T: Debug> []T::impl Debug {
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
    mut written := StringBuilder.()
    if value < 0 {
        written.push('-')
    }
    pushUnsigned(&mut written, value.unsignedAbs())
    text := str.(written)
    f.padNumber(&text)
}

writeUnsigned(f &mut Formatter&, value u128) FmtRes {
    mut written := StringBuilder.()
    pushUnsigned(&mut written, value)
    text := str.(written)
    f.padNumber(&text)
}

// the higher digits first, then the last one
pushUnsigned(out &mut StringBuilder, value u128) {
    if value >= 10 {
        pushUnsigned(&mut *out, value / 10)
    }
    out.push(digit(value % 10))
}

writeFloat(f &mut Formatter&, value f64) FmtRes => match f.spec().precision {
    .Some(precision) => writeFixed(f, value, precision),
    .None => writeSigned(f, i128.lossy(value)),
}

// `value` with `precision` digits after the point, rounded half to even. It is exact: a float is a whole
// number times a power of two, which is found by doubling or halving it. Past 18 digits it writes zeros.
writeFixed(f &mut Formatter&, value f64, precision uint) FmtRes {
    if value != value {
        return f.pad("NaN")
    }
    negative := value < 0.0
    mut rest := if negative { -value } else { value }
    if rest - rest != 0.0 {
        return f.pad(if negative { "-inf" } else { "inf" })
    }
    mut halved := 0u128
    for rest >= 9007199254740992.0 {
        rest /= 2.0
        halved += 1
    }
    mut doubled := 0u128
    for rest != f64.lossy(u64.lossy(rest)) {
        rest *= 2.0
        doubled += 1
    }
    // too large to scale: only the whole part is written
    if halved > 14 {
        return writeSigned(f, i128.lossy(value))
    }
    shown := if precision > 18 { 18uint } else { precision }
    mut unit := 1u128
    for _ in 0..shown {
        unit *= 10
    }
    mut scaled := u128.(u64.lossy(rest)) * unit
    scaled = scaled << halved
    if doubled >= 128 {
        scaled = 0
    } else if doubled > 0 {
        quotient := scaled >> doubled
        remainder := scaled - (quotient << doubled)
        half := 1u128 << (doubled - 1)
        up := remainder > half || (remainder == half && quotient % 2 == 1)
        scaled = if up { quotient + 1 } else { quotient }
    }

    mut written := StringBuilder.()
    if negative {
        written.push('-')
    }
    pushUnsigned(&mut written, scaled / unit)
    if precision > 0 {
        written.push('.')
        mut place := unit / 10
        for _ in 0..shown {
            written.push(digit(scaled / place % 10))
            place /= 10
        }
        for _ in shown..precision {
            written.push('0')
        }
    }
    text := str.(written)
    f.padNumber(&text)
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
