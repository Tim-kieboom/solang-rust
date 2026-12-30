import (
        crate.ffi.CSize
        crate.ptr.PtrMut
        crate.io.eprintln
        crate.panic.panic
        crate.iter.{Len, Cap, Windows}
        crate.cmp.Ordering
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

    /// `a[i]`, or `None` where that would panic.
    pub get(&this, index uint) ?&T => if index < this.length { Some(&this[index]) } else { None }

    /// Where the elements that `holds` says yes to end, which come before all others.
    pub partitionPoint<F: FnMut(&T) bool>(&this, mut holds F) uint {
        mut low := 0uint
        mut high := this.length
        for low < high {
            middle := low + (high - low) / 2
            if holds(&this[middle]) { low = middle + 1 } else { high = middle }
        }
        low
    }

    /// Each run of `size` neighbours, from the front.
    pub windows(&this, size uint) Windows<T>& {
        if size == 0 {
            panic("a window holds at least one value")
        }
        Windows(of: this.asSlice(), size:, at: 0uint)
    }

    /// Sorts by `compare`; values that are equal keep their order.
    pub sortBy<F: FnMut(&T, &T) Ordering>(&mut this, mut compare F) {
        mut less := Fn{a &T, b &T => compare(a, b) is .Less}
        this.mergeSort(&mut less, 0uint, this.length)
    }

    // a merge sort without a second array: it only swaps, so a panic in `less` leaves every value once

    mergeSort<F: FnMut(&T, &T) bool>(&mut this, less &mut F, from uint, to uint) {
        if to - from < 2 {
            return
        }
        middle := from + (to - from) / 2
        this.mergeSort(less, from, middle)
        this.mergeSort(less, middle, to)
        this.merge(less, from, middle, to)
    }

    /// Makes one sorted run of the two that meet at `middle`.
    merge<F: FnMut(&T, &T) bool>(&mut this, less &mut F, from uint, middle uint, to uint) {
        if from == middle || middle == to {
            return
        }
        if to - from == 2 {
            if less(&this[middle], &this[from]) {
                this.swap(from, middle)
            }
            return
        }
        // half of the longer run, and what of the other goes before its middle
        mut first := from
        mut second := middle
        if middle - from > to - middle {
            first = from + (middle - from) / 2
            mut end := to
            for second < end {
                half := second + (end - second) / 2
                if less(&this[half], &this[first]) { second = half + 1 } else { end = half }
            }
        } else {
            second = middle + (to - middle) / 2
            mut end := middle
            for first < end {
                half := first + (end - first) / 2
                if less(&this[second], &this[half]) { end = half } else { first = half + 1 }
            }
        }
        this.reverse(first, middle)
        this.reverse(middle, second)
        this.reverse(first, second)
        joined := first + (second - middle)
        this.merge(less, from, first, joined)
        this.merge(less, joined, second, to)
    }

    reverse(&mut this, from uint, to uint) {
        mut low := from
        mut high := to
        for low + 1 < high {
            high -= 1
            this.swap(low, high)
            low += 1
        }
    }

    swap(&mut this, one uint, other uint) {
        this.check(one)
        this.check(other)
        unsafe {
            first := this.data.add(one).read()
            second := this.data.add(other).read()
            this.data.add(one).write(second)
            this.data.add(other).write(first)
        }
    }

    /// The elements by reference, from the front.
    pub iter(&this) SliceItems<T>& => sliceIter(this.asSlice())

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

    /// The array as `[&]T`, which `&xs` turns into where a slice is wanted.
    pub(crate) asSlice(&this) [&]T => sliceOf(this, this.data, this.length)

    /// The array as `[&mut]T`.
    pub(crate) asSliceMut(&mut this) [&mut]T {
        data := this.data
        length := this.length
        sliceOfMut(this, data, length)
    }

    /// What `for x in xs` loops over: the elements and the memory are the iterator's from here on.
    pub intoIter(this) Remaining<T> {
        rest := Remaining(data: this.data, at: 0uint, length: this.length)
        forget(this)
        rest
    }

    /// The elements go in index order (GRAMMAR 5.16), then the memory they were in.
    impl Drop drop(&mut this) {
        mut rest := Remaining(data: this.data, at: 0uint, length: this.length)
        rest.dropElements()
    }
}
DynArray<T>::where T: PartialEq {
    pub contains(&this, value &T) bool {
        for at in 0uint..this.length {
            if this[at] == *value { return true }
        }
        false
    }
}

DynArray<T>::where T: Ord {
    /// Sorts from the smallest up; values that are equal keep their order.
    pub sort(&mut this) {
        mut less := Fn{a &T, b &T => *a < *b}
        this.mergeSort(&mut less, 0uint, this.length)
    }
}
