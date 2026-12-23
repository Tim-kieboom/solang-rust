// std.fs (docs/PRELUDE.md 8): files. A stub: the signatures are the contract, the bodies are placeholders.

import crate.io.IoError

pub struct File(path str)

File::{
    pub create(path &str) Res<This, IoError> => Err(.Other("std.fs is a stub"))

    pub open(path &str) Res<This, IoError> => Err(.Other("std.fs is a stub"))

    pub writeAll(&mut this, text &str) Res<none, IoError> => Ok
}

pub readToString(path &str) Res<str, IoError> => Err(.Other("std.fs is a stub"))

pub exists(path &str) bool => false
