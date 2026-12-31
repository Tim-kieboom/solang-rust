// std.env (docs/PRELUDE.md 8): the process environment. A stub: the signatures are the contract, the bodies are placeholders.

import (
    crate.ffi.CSize
    crate.ptr.Ptr
)

// The compiler or the runtime provides these.
extern "C" (
    unsafe solArgumentCount() CSize
    unsafe solArgument(index CSize) Ptr<u8>
)

/// The arguments the program was started with, its name first. Panics when one is not UTF-8.
pub args() [dyn]str {
    mut all := [dyn]str.()
    count := uint.(unsafe { solArgumentCount() })
    for index in 0..count {
        all.push(argument(unsafe { solArgument(CSize.(index)) }))
    }
    all
}

/// The text of a string of C, which ends at its first 0.
argument(start Ptr<u8>) str {
    mut bytes := [dyn]u8.()
    mut at := start
    for {
        byte := unsafe { at.read() }
        if byte == 0u8 { break }
        bytes.push(byte)
        at = at.add(1)
    }
    match str.fromUtf8(bytes) {
        Some(text) => text,
        None => panic("an argument of the program is not UTF-8"),
    }
}
pub var(name &str) ?str => todo("")
pub currentDir() str => todo("")
