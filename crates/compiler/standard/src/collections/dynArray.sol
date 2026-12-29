import (
        crate.ffi.CSize
        crate.ptr.PtrMut
        crate.io.eprintln
        crate.panic.panic
        crate.iter.{Len, Cap}
        crate.mem.{realloc, free, abort, drop, forget, sizeOf}
)

/// `[dyn]T` (GRAMMAR 3.3): the compiler names this struct where the array is written.
#[lang(DynArray)]
pub struct DynArray<T>(data PtrMut<T>, capacity uint, length uint)::{
    
    /// `[dyn]T.()`.
    pub const This.() => This(data: PtrMut<T>.(0uint), capacity: 0, length: 0)
    
    impl const Len len(&this) uint => this.length
    impl const Cap cap(&this) uint => this.capacity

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

    /// The elements go in index order (GRAMMAR 5.16), then the memory they were in.
    impl Drop drop(&mut this) {
        mut rest := Remaining(data: this.data, next: 0uint, length: this.length)
        rest.dropElements()
    }
}