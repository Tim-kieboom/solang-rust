// std.system: what `main` is handed (GRAMMAR 11.1).

import crate.fs.Fs

/// The capabilities of a program, one field for each kind that is built.
#[lang(System)]
pub struct System(pub fs Fs)
