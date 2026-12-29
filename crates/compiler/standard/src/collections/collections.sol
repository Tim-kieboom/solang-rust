// std.collections (docs/PRELUDE.md 8): containers. So far `Map`, and what the arrays are made of.

import (
        crate.ffi.CSize
        crate.mem.{realloc, free, abort, drop, forget, sizeOf}
        crate.ptr.PtrMut
        crate.iter.Len
        crate.io.eprintln
        crate.panic.panic
)

/// Hash map; iteration order is unspecified. A stub: its methods need a bound on the keys.
pub struct Map<K, V>(entries [dyn](K, V))

/// What a dropped array still holds. It is a value of its own so that it is dropped when the `drop` of an
/// element panics, which drops the elements after that one and frees the memory.
pub struct Remaining<T>(data PtrMut<T>, at uint, length uint)

Remaining<T>::{
    dropElements(&mut this) {
        for this.at < this.length {
            index := this.at
            this.at += 1
            drop(unsafe { this.data.add(index).read() })
        }
    }

    impl Drop drop(&mut this) {
        this.dropElements()
        unsafe { free(this.data.cast<u8>()) }
    }
}