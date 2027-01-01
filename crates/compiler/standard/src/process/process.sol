// std.process (docs/PRELUDE.md 8): `Process`, the capability that starts programs (GRAMMAR 11). A started program
// is outside the model, so `&Process` reaches everything. Its number says which backend it has, 0 the operating
// system and any other that of a test, which has none.

import (
    crate.io.IoError
    crate.ffi.CSize
    crate.mem.free
    crate.ptr.{Ptr, PtrMut}
    crate.str.Utf8
)

// The interpreter provides this, and `runtime/process.c` of the backend for a built program. `words` is the
// program and its arguments, each ended by a 0. What it gives is a block of `malloc`: four numbers of 8 bytes,
// the lowest first, that say what came of it, the exit status and the two lengths, then the bytes of the
// standard output and of the error stream.
extern "C" (
    unsafe solProcessRun(processes CSize, words Ptr<u8>, length CSize) PtrMut<u8>
)

/// A program to start: its name, looked up as a shell does, and its arguments without that name.
pub struct Command(pub program str, pub args [dyn]str)

/// What a program that has ended left. The status of one that a signal ended is 128 and the signal.
pub struct Output(pub status int, pub stdout str, pub stderr str)

/// The right to start programs. `main` and the harness of a test hand it out, nothing else makes one.
#[lang(Process)]
#[capability(process)]
pub struct Process(processes uint)::{
    /// Runs `command` to its end, with nothing on its standard input. An exit status other than 0 is no error.
    pub run(&this, command &Command) Res<Output, IoError> {
        if this.processes != 0 { panic("a test cannot start a program") }
        mut words := [dyn]u8.()
        addWord(&mut words, &command.program)?
        for argument in &command.args {
            addWord(&mut words, argument)?
        }
        // UTF-8 and zeroes are UTF-8, so this is always text
        match str.fromUtf8Owned(words) {
            Some(text) => this.started(&text),
            None => panic("the words of a command are not UTF-8"),
        }
    }

    started(&this, words &str) Res<Output, IoError> {
        block := unsafe {
            solProcessRun(CSize.(this.processes), Ptr<u8>.(words), CSize.(words.len()))
        }
        output := outputOf(block)
        unsafe { free(block) }
        output
    }
}

// ends `word` with the 0 that parts it from the next one
addWord(words &mut [dyn]u8, word &str) Res<none, IoError> {
    start := Ptr<u8>.(word)
    for at in 0uint..word.len() {
        byte := unsafe { start.add(at).read() }
        if byte == 0u8 { return Err(IoError.Other("an argument holds a 0".copy)) }
        words.push(byte)
    }
    words.push(0u8)
    Ok
}

outputOf(block PtrMut<u8>) Res<Output, IoError> {
    outcome := number(block, 0uint)
    if outcome == 1 { return Err(IoError.NotFound) }
    if outcome == 2 { return Err(IoError.PermissionDenied) }
    if outcome != 0 { return Err(IoError.Other("the program cannot be run".copy)) }
    written := number(block, 16uint)
    status := unsafe { block.add(8uint).read() }
    Ok(Output(
        status: int.(status),
        stdout: textAt(block, 32uint, written)?,
        stderr: textAt(block, 32uint + written, number(block, 24uint))?,
    ))
}

number(block PtrMut<u8>, at uint) uint {
    mut value := 0uint
    for index in 0uint..8uint {
        byte := unsafe { block.add(at + 7uint - index).read() }
        value = value * 256 + uint.(byte)
    }
    value
}

textAt(block PtrMut<u8>, at uint, length uint) Res<str, IoError> {
    mut bytes := [dyn]u8.()
    for index in 0uint..length {
        bytes.push(unsafe { block.add(at + index).read() })
    }
    match str.fromUtf8Owned(bytes) {
        Some(text) => Ok(text),
        None => Err(IoError.Other("the output is not UTF-8".copy)),
    }
}
