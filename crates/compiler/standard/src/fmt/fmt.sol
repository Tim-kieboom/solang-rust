// std.fmt (docs/PRELUDE.md 8): formatting into any `Sink`. A stub: `FormatSpec` and `Align` come when a mock needs them.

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

/// What `Display` and `Debug` write into, whatever the sink is.
pub struct Formatter&(sink &mut dyn Sink)::{
    /// The formatter that writes into `sink`, for the printing functions of `std`.
    pub make(sink &mut dyn Sink) This => This(sink:)
    
    pub write(&mut this, text &str) FmtRes => this.sink.write(text)
    pub writeChar(&mut this, ch char) FmtRes => this.sink.writeChar(ch)

    /// Writes `text` with the width and alignment of the format spec. For a type with a `fmt` of its own the
    /// value is rendered into a temporary string first, then padded.
    pub pad(&mut this, text &str) FmtRes => todo()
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
    toString(&this) str => {
        mut builder := StringBuilder.()
        mut formatter := Formatter(sink: &mut builder)
        this.fmt(&mut formatter)
            .Err{panic("a `Display` returned an error")}
        str.(builder)
    }
}

