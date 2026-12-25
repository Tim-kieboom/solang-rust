// std.collections (docs/PRELUDE.md 8): containers. A stub: only `Map` so far.

import crate.ffi.CSize
import crate.mem.{realloc, free, abort, drop}
import crate.ptr.PtrMut
import crate.iter.Len
import crate.io.eprintln
import crate.panic.panic

/// Hash map; iteration order is unspecified. A stub: its methods come with typeck.
pub struct Map<K, V>(entries [dyn](K, V))

/// `[dyn]T` (GRAMMAR 3.3): the compiler names this struct where the array is written.
pub struct DynArray<T>(data PtrMut<T>, capacity uint, length uint)

/// `[dyn]T.()`.
pub emptyDynArray<T>() DynArray<T> => DynArray<T>(data: PtrMut<T>.(0uint), capacity: 0, length: 0)

DynArray<T>::{
    pub push(&mut this, value T) {
        if this.length == this.capacity {
            this.grow()
        }
        unsafe {
            this.data.add(this.length).write(value)
        }
        this.length += 1
    }

    pub pop(&mut this) ?T {
        if this.length == 0 {
            return None
        }
        this.length -= 1
        Some(unsafe { this.data.add(this.length).read() })
    }

    /// `a[i]` where the element is read.
    index(&this, index uint) &T {
        this.check(index)
        unsafe { this.data.add(index).asRef() }
    }

    /// `a[i]` where the element is changed.
    indexMut(&mut this, index uint) &mut T {
        this.check(index)
        unsafe { this.data.add(index).asMut() }
    }

    check(&this, index uint) {
        if index >= this.length {
            panic("index out of range")
        }
    }

    /// Room for twice as many values.
    grow(&mut this) {
        capacity := if this.capacity == 0 { 4 } else { this.capacity * 2 }
        size := CSize.(capacity * sizeOf<T>())
        memory := unsafe { realloc(this.data.cast<u8>(), size) }
        if uint.(memory) == 0 {
            eprintln("out of memory")
            abort()
        }
        this.data = memory.cast<T>()
        this.capacity = capacity
    }

    impl Len {
        len(&this) uint => this.length
    }

    /// The elements go in index order (GRAMMAR 5.16), then the memory they were in.
    impl Drop drop(&mut this) {
        mut index := 0uint
        for index < this.length {
            drop(unsafe { this.data.add(index).read() })
            index += 1
        }
        unsafe { free(this.data.cast<u8>()) }
    }
}
