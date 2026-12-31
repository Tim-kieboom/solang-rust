// std.env (docs/PRELUDE.md 8): the process environment. A stub: the signatures are the contract, the bodies are placeholders.

import (
    crate.ffi.CSize
    crate.iter.Iterator
    crate.ptr.Ptr
)

// The compiler or the runtime provides these.
extern "C" (
    unsafe solArgumentCount() CSize
    unsafe solArgument(index CSize) Ptr<u8>
)

/// The arguments the program was started with, its name first.
pub args() Args => Args(at: 0uint, count: uint.(unsafe { solArgumentCount() }))

// what `args` gives: each argument as it is asked for, which panics when it is not UTF-8
pub struct Args(at uint, count uint)::{
    
    pub len(&this) uint => this.count
    impl Iterator {
        type Item := str

        next(&mut this) ?str {
            if this.at >= this.count {
                return None
            }
            start := unsafe { solArgument(CSize.(this.at)) }
            this.at += 1
            Some(argument(start))
        }
    }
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
