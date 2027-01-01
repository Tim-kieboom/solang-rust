// std.system: what `main` is handed (GRAMMAR 11.1).

import (
    crate.env.Env
    crate.fs.Fs
    crate.process.Process
)

/// The capabilities of a program, one field for each kind that is built.
#[lang(System)]
pub struct System(pub fs Fs, pub env Env, pub process Process)
