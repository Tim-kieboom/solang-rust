// std.fs (docs/PRELUDE.md 8): files. A stub: the signatures are the contract, the bodies are placeholders.

import (
    crate.io.IoError
    crate.fmt.FmtRes
)

pub struct File(path str)::{
    pub create(path &str) Res<This, IoError> => todo("")

    pub open(path &str) Res<This, IoError> => todo("")

    pub writeAll(&mut this, text &str) Res<none, IoError> => todo("")

    /// Buffered: a failed write can show up only at `close`.
    pub print(&mut this, value impl Display) Res<none, IoError> => todo("")

    /// Writes out the buffer and reports a failed write. A file dropped without `close` loses that error, and
    /// with it possibly the end of the file.
    pub close(this) Res<none, IoError> => todo("")

    impl Sink {
        write(&mut this, text &str) FmtRes => todo("")
        writeChar(&mut this, ch char) FmtRes => todo("")
    }
}

pub readToString(path &str) Res<str, IoError> => todo("")
pub exists(path &str) bool => todo("")
