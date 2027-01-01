// std.fmt (docs/PRELUDE.md 8): formatting into any `Sink`.

import (
    crate.panic.panic
    crate.str.Utf8
)

/// A formatting write failed and the `fmt` has to stop. It carries nothing: the sink keeps what went wrong.
pub type FmtError := distinct none
pub FmtError::This.() => This.(())

pub type FmtRes := Res<none, FmtError>

/// Where formatted text goes: a string, a file, the console.
pub trait Sink {
    write(&mut this, text &str) FmtRes
    /// Writes one `char`, as its UTF-8 bytes through `write`.
    writeChar(&mut this, ch char) FmtRes {
        encoded := Utf8.of(ch)
        this.write(encoded.text())
    }
}

/// A string is a sink that does not fail.
StringBuilder::impl Sink {
    write(&mut this, text &str) FmtRes {
        this.pushStr(text)
        Ok(())
    }
    
    writeChar(&mut this, ch char) FmtRes {
        this.push(ch)
        Ok(())
    }
}

/// Where a format spec puts a value in its width: `<`, `^` or `>`, and `Unset` when it says none.
pub enum Align(Unset, Left, Center, Right)
Align::impl AutoClone {}

/// What follows the `:` in a hole of an f-string (GRAMMAR 5.1).
pub struct FormatSpec(
    pub fill char,
    pub align Align,
    pub sign bool,
    pub alternate bool,
    pub zeroPad bool,
    pub width ?uint,
    pub precision ?uint,
)
FormatSpec::impl AutoClone {}

/// The spec of a hole that says nothing.
plainSpec() FormatSpec => FormatSpec(
    fill: ' ',
    align: .Unset,
    sign: false,
    alternate: false,
    zeroPad: false,
    width: .None,
    precision: .None,
)

/// What `Display` and `Debug` write into, whatever the sink is.
pub struct Formatter&(sink &mut dyn Sink, spec FormatSpec)::{
    /// The formatter that writes into `sink`, for the printing functions of `std`.
    pub make(sink &mut dyn Sink) This => This(sink:, spec: plainSpec())

    pub spec(&this) FormatSpec => this.spec
    
    pub write(&mut this, text &str) FmtRes => this.sink.write(text)
    pub writeChar(&mut this, ch char) FmtRes => this.sink.writeChar(ch)

    /// Writes `text` with the precision, width, fill and alignment of the format spec. For a type with a `fmt`
    /// of its own the value is rendered into a temporary string first, then padded.
    pub pad(&mut this, text &str) FmtRes {
        cut := match this.spec.precision {
            .Some(count) => text.firstChars(count),
            .None => text,
        }
        this.aligned("", cut, .Left)
    }

    /// Writes the digits of a number, which may start with `-`, with the sign, zeros, width, fill and alignment
    /// of the format spec.
    pub padNumber(&mut this, text &str) FmtRes {
        negative := text.startsWith("-")
        digits := if negative { &text[1..] } else { text }
        sign := if negative { "-" } else if this.spec.sign { "+" } else { "" }
        if this.spec.zeroPad {
            this.write(sign)?
            length := sign.len() + digits.len()
            match this.spec.width {
                .Some(width) => if width > length { this.repeated('0', width - length)? },
                .None => (),
            }
            return this.write(digits)
        }
        this.aligned(sign, digits, .Right)
    }

    aligned(&mut this, sign &str, body &str, unset Align) FmtRes {
        length := sign.len() + body.charCount()
        width := match this.spec.width {
            .Some(width) => width,
            .None => 0uint,
        }
        padding := if width > length { width - length } else { 0uint }
        align := match this.spec.align {
            .Unset => unset,
            other => other,
        }
        before := match align {
            .Right => padding,
            .Center => padding / 2,
            _ => 0uint,
        }
        fill := this.spec.fill
        this.repeated(fill, before)?
        this.write(sign)?
        this.write(body)?
        this.repeated(fill, padding - before)
    }

    repeated(&mut this, ch char, count uint) FmtRes {
        for _ in 0..count {
            this.writeChar(ch)?
        }
        Ok
    }
}

// What an f-string is built with. The compiler calls these, which `#[lang(..)]` marks.

#[lang(formatStart)]
pub(crate) formatStart() StringBuilder => StringBuilder.()

#[lang(formatText)]
pub(crate) formatText(out &mut StringBuilder, text &str) => out.pushStr(text)

#[lang(formatDisplay)]
pub(crate) formatDisplay<T: Display + ?Sized>(out &mut StringBuilder, value &T) {
    mut formatter := Formatter.make(out)
    match value.fmt(&mut formatter) {
        .Ok(_) => (),
        .Err(_) => panic("a `Display` returned an error"),
    }
}

#[lang(formatDebug)]
pub(crate) formatDebug<T: Debug + ?Sized>(out &mut StringBuilder, value &T) {
    mut formatter := Formatter.make(out)
    value.debug(&mut formatter)
        .Err{panic("a `Debug` returned an error")}
}

/// The spec of a hole, from the parts the compiler passes. Without `hasWidth` the width says nothing, and
/// the same for the precision.
specOf(
    fill char,
    align u8,
    sign bool,
    zeroPad bool,
    hasWidth bool,
    width uint,
    hasPrecision bool,
    precision uint,
) FormatSpec {
    mut spec := plainSpec()
    spec.fill = fill
    spec.align = match align {
        1 => .Left,
        2 => .Center,
        3 => .Right,
        _ => .Unset,
    }
    spec.sign = sign
    spec.zeroPad = zeroPad
    if hasWidth { spec.width = .Some(width) }
    if hasPrecision { spec.precision = .Some(precision) }
    spec
}

#[lang(formatDisplaySpec)]
pub(crate) formatDisplaySpec<T: Display + ?Sized>(
    out &mut StringBuilder,
    value &T,
    fill char,
    align u8,
    sign bool,
    zeroPad bool,
    hasWidth bool,
    width uint,
    hasPrecision bool,
    precision uint,
) {
    mut formatter := Formatter.make(out)
    formatter.spec = specOf(fill, align, sign, zeroPad, hasWidth, width, hasPrecision, precision)
    match value.fmt(&mut formatter) {
        .Ok(_) => (),
        .Err(_) => panic("a `Display` returned an error"),
    }
}

#[lang(formatDebugSpec)]
pub(crate) formatDebugSpec<T: Debug + ?Sized>(
    out &mut StringBuilder,
    value &T,
    fill char,
    align u8,
    sign bool,
    zeroPad bool,
    hasWidth bool,
    width uint,
    hasPrecision bool,
    precision uint,
) {
    mut formatter := Formatter.make(out)
    formatter.spec = specOf(fill, align, sign, zeroPad, hasWidth, width, hasPrecision, precision)
    value.debug(&mut formatter)
        .Err{panic("a `Debug` returned an error")}
}

/// What the compiler writes the generated `debug` of an enum with.
#[lang(writeText)]
pub(crate) writeText(f &mut Formatter&, text &str) FmtRes => f.write(text)

#[lang(formatDone)]
pub(crate) formatDone(out StringBuilder) str => str.(out)

#[lang(Debug)]
#[implicit]
pub trait Debug {
    /// Not `fmt`: `x.fmt(f)` is always the one of `Display`.
    debug(&this, f &mut Formatter&) FmtRes {
        const match This.type {
            .Struct(info) => {
                f.write(This.type.name())?
                f.writeChar('(')?
                mut first := true
                const for field in info.fields() {
                    if !first { f.write(", ")? }
                    first = false
                    f.write(field.name)?
                    f.write(": ")?
                    get(this, field).debug(f)?
                }
                return f.writeChar(')')
            },
            // the compiler writes it: reflection does not reach a payload
            .Enum(_) => unreachable(),
            _ => constPanic("only a struct or an enum has a generated `debug`: write it")
        }
    }
}

#[lang(Display)]
pub trait Display {
    fmt(&this, f &mut Formatter&) FmtRes

    /// Panics when `fmt` fails: a string does not.
    displayStr(&this) str => {
        mut builder := StringBuilder.()
        mut formatter := Formatter.make(&mut builder)
        this.fmt(&mut formatter)
            .Err{panic("a `Display` returned an error")}
        str.(builder)
    }
}

