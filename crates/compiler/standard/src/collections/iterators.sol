// What `for x in xs` over a `[dyn]T` runs on; a borrowed array is looped over as its slice.

import (
        crate.iter.Iterator
        crate.ptr.PtrMut
)

/// The elements that `intoIter` took out of an array; what is left is dropped with it.
Remaining<T>::impl Iterator {
    type Item := T

    next(&mut this) ?T {
        if this.at >= this.length {
            return None
        }
        index := this.at
        this.at += 1
        Some(unsafe { this.data.add(index).read() })
    }
}
