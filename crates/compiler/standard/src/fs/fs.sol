// std.fs (docs/PRELUDE.md 8): files. `Fs` is the capability that reaches them (GRAMMAR 11); its number says which
// backend it has, 0 the operating system and 1 the files in memory of a test. `File` is a stub.

import (
    crate.io.IoError
    crate.fmt.FmtRes
    crate.ffi.{CInt, CSize}
    crate.ptr.{Ptr, PtrMut}
    crate.mem.{malloc, free}
    crate.str.Utf8
)

// The interpreter provides these, and `runtime/files.c` of the backend for a built program.
extern "C" (
    unsafe solFsWrite(files CSize, path Ptr<u8>, pathLength CSize, text Ptr<u8>, textLength CSize) CInt
    unsafe solFsLength(files CSize, path Ptr<u8>, pathLength CSize) CSize
    unsafe solFsRead(files CSize, path Ptr<u8>, pathLength CSize, into PtrMut<u8>, capacity CSize) CSize
)

/// The file system. `main` and the harness of a test hand it out, nothing else makes one; a copy shares the
/// right, and the files.
#[lang(Fs)]
#[capability(fs)]
pub struct Fs(files uint)::{
    /// The text of the file at `path`.
    pub readToString(&this, path &str) Res<str, IoError> {
        files := CSize.(this.files)
        name := Ptr<u8>.(path)
        nameLength := CSize.(path.len())
        // 0 for no such file, 1 for one that may not be read, otherwise the length and 2
        found := uint.(unsafe { solFsLength(files, name, nameLength) })
        if found == 0 { return Err(IoError.NotFound) }
        if found == 1 { return Err(IoError.PermissionDenied) }
        length := found - 2
        // one byte more: a request for none may give no memory
        buffer := unsafe { malloc(CSize.(length + 1)) }
        read := uint.(unsafe { solFsRead(files, name, nameLength, buffer, CSize.(length)) })
        mut bytes := [dyn]u8.()
        for at in 0uint..read {
            bytes.push(unsafe { buffer.add(at).read() })
        }
        unsafe { free(buffer) }
        match str.fromUtf8(bytes) {
            Some(text) => Ok(text),
            None => Err(IoError.Other("the file is not UTF-8".copy)),
        }
    }

    /// Makes `text` the whole content of the file at `path`.
    pub write(&this, path str, text str) Res<none, IoError> {
        failed := unsafe {
            solFsWrite(CSize.(this.files), Ptr<u8>.(&path), CSize.(path.len()), Ptr<u8>.(&text), CSize.(text.len()))
        }
        if failed != 0 { return Err(IoError.Other("the file cannot be written".copy)) }
        Ok
    }
}

pub struct File(path str)::{
    pub create(path &str) Res<This, IoError> => todo("")

    pub open(path &str) Res<This, IoError> => todo("")

    pub writeAll(&mut this, text &str) Res<none, IoError> => todo("")

    /// Buffered: a failed write can show up only at `close`.
    pub print(&mut this, value impl Display) Res<none, IoError> => todo("")

    /// Writes out the buffer and reports a failed write. A file dropped without `close` loses that error, and
    /// with it possibly the end of the file.
    pub close(this) Res<none, IoError> => todo("")

    impl Sink write(&mut this, text &str) FmtRes => todo("")
}

pub readToString(path &str) Res<str, IoError> => todo("")
pub exists(path &str) bool => todo("")
