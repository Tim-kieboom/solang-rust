// What `for` loops over a `[dyn]T` run on: `iter`, `iterMut` and `intoIter` give these.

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

/// The elements of a borrowed array, from the front.
pub struct ArrayItems<T>&(items &[dyn]T, at uint)

ArrayItems<T>::impl Iterator {
    type Item := &'This T

    next(&mut this) ?&'This T {
        if this.at >= this.items.len() {
            return None
        }
        index := this.at
        this.at += 1
        Some(&this.items[index])
    }
}

/// The elements of a mutably borrowed array, each given out once. The length cannot change while the array
/// is borrowed.
pub struct ArrayItemsMut<T>&(borrowed &[dyn]T, data PtrMut<T>, at uint, length uint)

ArrayItemsMut<T>::impl Iterator {
    type Item := &'This mut T

    next(&mut this) ?&'This mut T {
        if this.at >= this.length {
            return None
        }
        index := this.at
        this.at += 1
        Some(unsafe { this.data.add(index).asMutOnce(&*this.borrowed) })
    }
}
