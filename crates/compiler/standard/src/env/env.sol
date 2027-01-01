// std.env (docs/PRELUDE.md 8): the arguments, which are ambient, and `Env`, the capability that reaches the
// environment variables (GRAMMAR 11). Its number says which backend it has, 0 the operating system and any
// other that of a test, which has no variables. `currentDir` is a stub.

import (
    crate.ffi.CSize
    crate.iter.Iterator
    crate.mem.{malloc, free}
    crate.ptr.{Ptr, PtrMut}
    crate.str.Utf8
)

// The interpreter provides these, and `runtime/env.c` of the backend for a built program.
extern "C" (
    unsafe solEnvLength(vars CSize, name Ptr<u8>, nameLength CSize) CSize
    unsafe solEnvRead(vars CSize, name Ptr<u8>, nameLength CSize, into PtrMut<u8>, capacity CSize) CSize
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
    match str.fromUtf8Owned(bytes) {
        Some(text) => text,
        None => panic("an argument of the program is not UTF-8"),
    }
}
/// The environment variables of the program. `main` and the harness of a test hand it out, nothing else makes
/// one; a copy shares the right.
#[lang(Env)]
#[capability(env)]
pub struct Env(vars uint)::{
    /// The value of the variable called `name`, `None` when there is none. A value that is not UTF-8 panics.
    pub var(&this, name &str) ?str {
        vars := CSize.(this.vars)
        start := Ptr<u8>.(name)
        nameLength := CSize.(name.len())
        // 0 for no such variable, otherwise the length and 1
        found := uint.(unsafe { solEnvLength(vars, start, nameLength) })
        if found == 0 { return None }
        length := found - 1
        // one byte more: a request for none may give no memory
        buffer := unsafe { malloc(CSize.(length + 1)) }
        read := uint.(unsafe { solEnvRead(vars, start, nameLength, buffer, CSize.(length)) })
        mut bytes := [dyn]u8.()
        for at in 0uint..read {
            bytes.push(unsafe { buffer.add(at).read() })
        }
        unsafe { free(buffer) }
        match str.fromUtf8Owned(bytes) {
            Some(text) => Some(text),
            None => panic("an environment variable is not UTF-8"),
        }
    }
}

pub currentDir() str => todo("")
