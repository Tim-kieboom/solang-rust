// What the compiler makes of `[&]T` and `[&mut]T`: where one comes from, `s[i]`, and `for x in s`. A slice
// is read as the pointer and the length it is made of, until `sliceIn` of O152 is built.

import (
        crate.iter.Iterator
        crate.panic.panic
        crate.ptr.{Ptr, PtrMut}
)

// The pointer and the length that a slice is made of, in that order. Only this file relies on it.
struct SliceParts<T>(data PtrMut<T>, length uint)

/// The `length` values at `data` as a slice, which lives as long as `anchor`: what keeps the memory alive.
pub(crate) sliceOf<O, T>(anchor &O, data PtrMut<T>, length uint) [&]T {
    parts := SliceParts(data:, length:)
    unsafe { Ptr.from(&parts).cast<[&]T>().read() }
}

/// `sliceOf` through which the values can be changed.
pub(crate) sliceOfMut<O, T>(anchor &mut O, data PtrMut<T>, length uint) [&mut]T {
    mut parts := SliceParts(data:, length:)
    unsafe { PtrMut.from(&mut parts).cast<[&mut]T>().read() }
}

partsOf<T>(slice [&]T) SliceParts<T> => unsafe { Ptr.from(&slice).cast<SliceParts<T>>().read() }

/// `s[i]` where the element is read.
#[lang(sliceIndex)]
pub(crate) sliceIndex<T>(slice [&]T, index uint) &T {
    if index >= slice.len() {
        panic("index out of range")
    }
    data := partsOf(slice).data
    unsafe { data.add(index).asRefIn(slice) }
}

/// `s[i]` where the element is changed.
#[lang(sliceIndexMut)]
pub(crate) sliceIndexMut<T>(slice [&mut]T, index uint) &mut T {
    if index >= slice.len() {
        panic("index out of range")
    }
    data := partsOf(&*slice).data
    unsafe { data.add(index).asMutIn(slice) }
}

/// The elements of a slice, from the front.
pub struct SliceItems<T>&(items [&]T, at uint)

SliceItems<T>::impl Iterator {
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

/// The elements of a `[&mut]T`, each given out once. `borrowed` is the slice, which keeps it borrowed.
pub struct SliceItemsMut<T>&(borrowed [&]T, data PtrMut<T>, at uint, length uint)

SliceItemsMut<T>::impl Iterator {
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

/// What `for x in s` loops over.
#[lang(sliceIter)]
pub(crate) sliceIter<T>(slice [&]T) SliceItems<T>& => SliceItems(items: slice, at: 0)

/// What `for x in s` loops over for a `[&mut]T`.
#[lang(sliceIterMut)]
pub(crate) sliceIterMut<T>(slice [&mut]T) SliceItemsMut<T>& {
    parts := partsOf(&*slice)
    SliceItemsMut(borrowed: &*slice, data: parts.data, at: 0, length: parts.length)
}
