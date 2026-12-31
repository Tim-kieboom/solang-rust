// std.mem (docs/PRELUDE.md 8): memory.
// The bodies are placeholders: the compiler or the runtime provides these functions.

import (
    crate.io.eprintln
    crate.ffi.CSize
    crate.ptr.{Ptr, PtrMut}
)

/// The heap of C. `free` and `realloc` take `void *` in C, which `std.ffi` has no `CVoid` for yet.
extern "C" (
    pub unsafe malloc(size CSize) PtrMut<u8>
    pub unsafe realloc(memory PtrMut<u8>, size CSize) PtrMut<u8>
    pub unsafe free(memory PtrMut<u8>)
    pub abort() never
)

/// The bytes a value of `T` takes (GRAMMAR 5.31). Built into the compiler.
#[lang(sizeOf)]
pub sizeOf<T>() uint => unreachable()

/// Puts a value on the heap (GRAMMAR 5.32).
pub new<T>(value T) *T {
    // `malloc` may give nothing for no bytes
    size := if sizeOf<T>() == 0 { 1uint } else { sizeOf<T>() }
    memory := unsafe { malloc(CSize.(size)) }
    if uint.(memory) == 0 {
        eprintln("out of memory")
        abort()
    }
    place := memory.cast<T>()
    unsafe { place.write(value) }
    <*T>.(uint.(place))
}

/// Gives back the memory of a box, whose value is dropped by then. The compiler calls it.
#[lang(freeBox)]
pub(crate) freeBox(address uint) {
    unsafe { free(PtrMut<u8>.(address)) }
}

/// Puts `value` where `place` is and gives what was there.
pub replace<T>(place &mut T, value T) T {
    pointer := PtrMut.from(place)
    unsafe {
        old := pointer.read()
        pointer.write(value)
        old
    }
}

/// Takes `value` and ends its life early: it is dropped here.
pub drop<T>(value T) {}

/// Takes `value` and leaks it: its `Drop` never runs. Built into the compiler.
#[lang(forget)]
pub forget<T>(value T) {}
