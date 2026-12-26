// std.io (docs/PRELUDE.md 8): the console and the errors of input and output. A stub: `Read`, `Write` and the
// standard streams come when a mock needs them.

import crate.ffi.{CInt, CSize, CSSize}
import crate.ptr.Ptr
import crate.fmt.{Display, FmtError, Sink}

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
pub print(value impl Display) {
    emit(Console(file: 1), value, "")
}

/// `print`, followed by a line break.
pub println(value impl Display) {
    emit(Console(file: 1), value, "\n")
}

/// `println` to the error stream.
pub eprintln(value impl Display) {
    emit(Console(file: 2), value, "\n")
}

/// The end of a `main` that returns a `Res` (GRAMMAR 5.19): an `Err` is printed, and `true` says so.
pub reportMain<E: Display>(result Res<none, E>) bool => match result {
    .Ok(..) => false,
    .Err(error) => {
        eprintln(error)
        true
    },
}

/// The standard streams, by their number.
struct Console(file CInt)::{
    impl Sink write(&mut this, text &str) Res<none, FmtError> {
        _ := write(this.file, Ptr<u8>.(text), CSize.([..]u8.(text).len()))
        return .Ok
    }
}


emit(mut console Console, value impl Display, end &str) {
    mut into := Formatter.make(&mut console)
    _ := value.fmt(&mut into)
    _ := into.write(end)
}
