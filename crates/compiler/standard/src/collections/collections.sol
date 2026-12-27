// std.collections (docs/PRELUDE.md 8): containers. A stub: only `Map` so far.

import crate.ffi.CSize
import crate.mem.{realloc, free, abort, drop, forget, sizeOf}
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
        unsafe { this.data.add(index).asRefIn(this) }
    }

    /// `a[i]` where the element is changed.
    indexMut(&mut this, index uint) &mut T {
        this.check(index)
        unsafe { this.data.add(index).asMutIn(this) }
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
        mut rest := Remaining(data: this.data, next: 0uint, length: this.length)
        rest.dropElements()
    }
}

/// What a dropped array still holds. It is a value of its own so that it is dropped when the `drop` of an
/// element panics, which drops the elements after that one and frees the memory.
struct Remaining<T>(data PtrMut<T>, next uint, length uint)

Remaining<T>::{
    dropElements(&mut this) {
        for this.next < this.length {
            index := this.next
            this.next += 1
            drop(unsafe { this.data.add(index).read() })
        }
    }

    impl Drop drop(&mut this) {
        this.dropElements()
        unsafe { free(this.data.cast<u8>()) }
    }
}

/// What a `[]T` holds, whose `Drop` is the one of the array: the compiler names it where one is dropped.
pub struct FixedArray<T>(data PtrMut<T>, length uint)

/// `[]T.(list)` (GRAMMAR 5.15): the memory is cut to the elements, which are not copied one by one.
pub fixedArray<T>(list [dyn]T) []T {
    length := list.length
    mut data := PtrMut<T>.(0uint)
    if length == 0 {
        unsafe { free(list.data.cast<u8>()) }
    } else {
        size := CSize.(length * sizeOf<T>())
        memory := unsafe { realloc(list.data.cast<u8>(), size) }
        if uint.(memory) == 0 {
            eprintln("out of memory")
            abort()
        }
        data = memory.cast<T>()
    }
    forget(list)
    []T.(FixedArray<T>(data: data, length: length))
}

FixedArray<T>::{
    /// `Remaining` frees the memory when it is dropped.
    impl Drop drop(&mut this) {
        mut rest := Remaining(data: this.data, next: 0uint, length: this.length)
        rest.dropElements()
    }
}
