import (
        crate.ffi.CSize
        crate.ptr.PtrMut
        crate.io.eprintln
        crate.panic.panic
        crate.iter.{Len, Cap, RangeFull}
        crate.marker.Clone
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
        
        unsafe{ this.data.add(this.length).write(value) }
        this.length += 1
    }

    pub pop(&mut this) ?T {
        if this.length == 0 {
            return None
        }
        this.length -= 1
        Some(unsafe { this.data.add(this.length).read() })
    }

    /// Puts `value` before the element at `at`, or after the last one when `at` is `len()`.
    pub insert(&mut this, at uint, value T) {
        if at > this.length {
            panic("index out of range")
        }
        if this.length == this.capacity {
            this.grow()
        }
        mut to := this.length
        for to > at {
            unsafe { this.data.add(to).write(this.data.add(to - 1).read()) }
            to -= 1
        }
        unsafe{ this.data.add(at).write(value) }
        this.length += 1
    }

    /// Takes out the element at `at`, and moves those after it down.
    pub remove(&mut this, at uint) T {
        this.check(at)
        value := unsafe { this.data.add(at).read() }
        for index in at + 1..this.length {
            unsafe { this.data.add(index - 1).write(this.data.add(index).read()) }
        }
        this.length -= 1
        value
    }

    pub removeFirst(&mut this) T => this.remove(0)

    /// Drops every element, in index order. The room they were in is kept.
    pub clear(&mut this) {
        // the array holds nothing while they are dropped, so that a panic there drops none of them twice
        mut rest := Remaining(data: this.data, at: 0uint, length: this.length)
        capacity := this.capacity
        this.data = PtrMut<T>.(0uint)
        this.capacity = 0
        this.length = 0
        rest.dropElements()
        this.data = rest.data
        this.capacity = capacity
        forget(rest)
    }

    /// Makes room for `additional` more elements than there are.
    pub reserve(&mut this, additional uint) {
        needed := this.length + additional
        if needed > this.capacity {
            doubled := this.capacity * 2
            this.growTo(if needed > doubled { needed } else { doubled })
        }
    }

    /// Takes every element out, as `xs.drain(..)`: the array is empty at once, and what the caller does not
    /// take is dropped with the iterator.
    pub drain(&mut this, all RangeFull) Remaining<T> {
        rest := Remaining(data: this.data, at: 0uint, length: this.length)
        this.data = PtrMut<T>.(0uint)
        this.capacity = 0
        this.length = 0
        rest
    }

    /// What `for x in xs` loops over: the elements and the memory are the iterator's from here on.
    pub intoIter(this) Remaining<T> {
        rest := Remaining(data: this.data, at: 0uint, length: this.length)
        forget(this)
        rest
    }
    
    /// The array as `[&]T`, which `&xs` turns into where a slice is wanted.
    pub(crate) const asSlice(&this) [&]T => sliceOf(this, this.data, this.length)

    /// The array as `[&mut]T`.
    pub(crate) const asSliceMut(&mut this) [&mut]T {
        data := this.data
        length := this.length
        sliceOfMut(this, data, length)
    }

    /// `a[i]` where the element is read.
    const index(&this, index uint) &T {
        this.check(index)
        unsafe { this.data.add(index).asRefIn(this) }
    }

    /// `a[i]` where the element is changed.
    const indexMut(&mut this, index uint) &mut T {
        this.check(index)
        unsafe { this.data.add(index).asMutIn(this) }
    }

    const check(&this, index uint) {
        if index >= this.length {
            panic("index out of range")
        }
    }
    
    /// Room for twice as many values.
    grow(&mut this) {
        this.growTo(if this.capacity == 0 { 4 } else { this.growCapacity() })
    }

    /// Moves the values to room for `capacity` of them.
    growTo(&mut this, capacity uint) {
        size := CSize.(capacity * sizeOf<T>())
        memory := unsafe { realloc(this.data.cast<u8>(), size) }
        if uint.(memory) == 0 {
            eprintln("out of memory")
            abort()
        }
        this.data = memory.cast<T>()
        this.capacity = capacity
    }

    const growCapacity(&this) uint => this.cap() * 2

    /// The elements go in index order (GRAMMAR 5.16), then the memory they were in.
    impl Drop drop(&mut this) {
        mut rest := Remaining(data: this.data, at: 0uint, length: this.length)
        rest.dropElements()
    }
}

DynArray<T>::where T: Clone {
    /// `[dyn]T.(slice)`: a new array with a copy of each element of the slice.
    pub This.(items [&]T) {
        mut copied := [dyn]T.()
        for item in items {
            copied.push(item.copy)
        }
        copied
    }
}
