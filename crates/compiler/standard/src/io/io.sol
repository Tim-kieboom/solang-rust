// std.io (docs/PRELUDE.md 8): the console and the errors of input and output. A stub: `Read`, `Write` and the
// standard streams come when a mock needs them.

import crate.ffi.{CInt, CSize, CSSize}
import crate.ptr.Ptr

/// POSIX `write`. GRAMMAR 5.21 would have it `unsafe`, for its raw pointer; `unsafe` calls are not typed yet.
extern "C" (
    write(fd CInt, buffer Ptr<u8>, length CSize) CSSize
)

pub enum IoError(
    NotFound,
    PermissionDenied,
    Other(str),
)

/// Writes to standard output. A failed write (a closed pipe) is dropped.
pub print(value impl Display) => todo()

// until there are traits, `println` takes text only and `printInt` stands in for the `Display` of numbers

/// `print`, followed by a line break.
pub println(text &str) {
    writeOut(text)
    writeOut("\n")
}

/// Writes `value` in decimal to standard output.
pub printInt(value int) {
    if value < 0 {
        writeOut("-")
    }
    writeDigits(value)
}

pub eprintln(value impl Display) => todo()

writeOut(text &str) {
    _ := write(1, Ptr<u8>.(text), CSize.([..]u8.(text).len()))
}

// the digits of `value` without its sign, which is never made positive as a whole: the smallest `int` cannot be
writeDigits(value int) {
    if value <= -10 || value >= 10 {
        writeDigits(value / 10)
    }
    writeOut(digit(value % 10))
}

digit(last int) &str => match last {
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
