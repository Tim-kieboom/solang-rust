//! `malloc`, `realloc` and `free` of `std.mem`, on the heap of the interpreter, which knows which allocations
//! are alive.

use interpreter::{RunError, Value};

use super::interpreter::{assert_run, returns};

/// `f` returns a `u32`; `source` is its body, in an `unsafe` block.
fn program(body: &str) -> String {
    format!(
        "import std.mem.{{malloc, realloc, free}}\nimport std.ffi.CSize\nimport std.ptr.PtrMut\n\
         words(count uint) PtrMut<u32> => unsafe {{ malloc(CSize.(count * sizeOf<u32>())).cast<u32>() }}\n\
         f() u32 => unsafe {{\n{body}\n}}"
    )
}

#[track_caller]
fn gives(body: &str, expected: u32) {
    returns(&program(body), Value::Uint(expected.into()));
}

#[track_caller]
fn fails(body: &str, expected: RunError) {
    assert_run(&program(body), Err(expected));
}

#[test]
fn memory_of_the_heap_is_written_and_read() {
    gives(
        "p := words(2)\n p.write(3)\n p.add(1).write(40)\n sum := p.read() + p.add(1).read()\n free(p.cast<u8>())\n sum",
        43,
    );
    // two allocations are apart
    gives(
        "a := words(1)\n b := words(1)\n a.write(1)\n b.write(2)\n a.read() * 10 + b.read()",
        12,
    );
}

#[test]
fn realloc_keeps_what_was_there() {
    gives(
        "p := words(1)\n p.write(7)\n q := realloc(p.cast<u8>(), CSize.(64)).cast<u32>()\n q.add(15).write(1)\n q.read() + q.add(15).read()",
        8,
    );
    // and a smaller one as much as it holds
    gives(
        "p := words(4)\n p.write(9)\n realloc(p.cast<u8>(), CSize.(4)).cast<u32>().read()",
        9,
    );
}

#[test]
fn memory_that_was_freed_is_gone() {
    fails(
        "p := words(1)\n p.write(1)\n free(p.cast<u8>())\n p.read()",
        RunError::UseAfterFree,
    );
    fails(
        "p := words(1)\n free(p.cast<u8>())\n p.write(1)\n 0",
        RunError::UseAfterFree,
    );
    // `realloc` always moves here, so a pointer kept from before is found
    fails(
        "p := words(1)\n p.write(1)\n q := realloc(p.cast<u8>(), CSize.(4))\n p.read()",
        RunError::UseAfterFree,
    );
}

#[test]
fn an_access_outside_an_allocation_is_found() {
    fails("p := words(2)\n p.add(2).read()", RunError::OutOfBounds);
    fails(
        "p := words(2)\n p.add(2).write(1)\n 0",
        RunError::OutOfBounds,
    );
    // more than there is gives the null pointer, as in C
    fails("p := words(268435456)\n p.read()", RunError::OutOfBounds);
}

#[test]
fn only_a_live_allocation_is_freed() {
    fails(
        "p := words(1)\n free(p.cast<u8>())\n free(p.cast<u8>())\n 0",
        RunError::BadFree,
    );
    fails(
        "p := words(2)\n free(p.add(1).cast<u8>())\n 0",
        RunError::BadFree,
    );
    fails(
        "mut n := 1u8\n free(PtrMut.from(&mut n))\n 0",
        RunError::BadFree,
    );
}
