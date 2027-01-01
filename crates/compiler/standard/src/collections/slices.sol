// What the compiler makes of `[&]T` and `[&mut]T`: where one comes from, `s[i]`, `s[a..b]`, also of a text,
// and `for x in s`. A slice
// is read as the pointer and the length it is made of, until `sliceIn` of O152 is built.

import (
        crate.iter.{Iterator, Windows}
        crate.cmp.Ordering
        crate.collections.SliceItems
        crate.mem.drop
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

// The methods every array shares (GRAMMAR 2.3): method lookup reaches them from `[N]T` and `[dyn]T` too.
<T> [..]T::{
    
    impl const Len len(&this) uint => this.len() //is internal len
    pub lastIndex(&this) ?uint => if this.len() == 0 { None } else { Some(this.len() - 1) }
    
    /// `a[i]`, or `None` where that would panic.
    pub get(&this, index uint) ?&T => if index < this.len() { Some(&this[index]) } else { None }

    pub first(&this) ?&T => this.get(0uint)

    pub last(&this) ?&T => this.lastIndex().Some{this.get(it)}.else{None}

    /// Where the elements that `holds` says yes to end, which come before all others.
    pub partitionPoint<F: FnMut(&T) bool>(&this, mut holds F) uint {
        mut low := 0uint
        mut high := this.len()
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
        Windows(of: this, size:, at: 0uint)
    }

    /// Sorts by `compare`; values that are equal keep their order.
    pub sortBy<F: FnMut(&T, &T) Ordering>(&mut this, mut compare F) {
        mut less := Fn{a &T, b &T => compare(a, b) is .Less}
        this.mergeSort(&mut less, 0uint, this.len())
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
        if one >= this.len() || other >= this.len() {
            panic("index out of range")
        }
        data := partsOf(&*this).data
        unsafe {
            first := data.add(one).read()
            second := data.add(other).read()
            data.add(one).write(second)
            data.add(other).write(first)
        }
    }

    /// The elements by reference, from the front.
    pub iter(&this) SliceItems<T>& => sliceIter(this)
}

<T: PartialEq> [..]T::{
    pub contains(&this, value &T) bool {
        for at in 0uint..this.len() {
            if this[at] == *value { return true }
        }
        false
    }
    
    pub startsWith(&this, slice [&]T) bool => this.len() >= slice.len() && this[0..slice.len()] == slice
}

<T: Ord> [..]T::{
    /// Sorts from the smallest up; values that are equal keep their order.
    pub sort(&mut this) {
        mut less := Fn{a &T, b &T => *a < *b}
        this.mergeSort(&mut less, 0uint, this.len())
    }
}

/// `s[i]` where the element is read.
#[lang(sliceIndex)]
pub(crate) const sliceIndex<T>(slice [&]T, index uint) &T {
    if index >= slice.len() {
        panic("index out of range")
    }
    data := partsOf(slice).data
    unsafe { data.add(index).asRefIn(slice) }
}

/// `s[i]` where the element is changed.
#[lang(sliceIndexMut)]
pub(crate) const sliceIndexMut<T>(slice [&mut]T, index uint) &mut T {
    if index >= slice.len() {
        panic("index out of range")
    }
    data := partsOf(&*slice).data
    unsafe { data.add(index).asMutIn(slice) }
}

/// Where the range from `start` ends in `length` values: at `end`, after it when the range is `inclusive`,
/// or at `length` when it has no end (`toEnd`).
rangeEnd(length uint, start uint, end uint, toEnd bool, inclusive bool) uint {
    if inclusive && end >= length {
        panic("range out of bounds")
    }
    past := if toEnd { length } else if inclusive { end + 1 } else { end }
    if past > length || start > past {
        panic("range out of bounds")
    }
    past
}

/// `&s[a..b]` where the part is read.
#[lang(sliceRange)]
pub(crate) const sliceRange<T>(slice [&]T, start uint, end uint, toEnd bool, inclusive bool) [&]T {
    past := rangeEnd(slice.len(), start, end, toEnd, inclusive)
    data := partsOf(slice).data
    sliceOf(slice, unsafe { data.add(start) }, past - start)
}

/// `&mut s[a..b]` where the part is changed.
#[lang(sliceRangeMut)]
pub(crate) const sliceRangeMut<T>(slice [&mut]T, start uint, end uint, toEnd bool, inclusive bool) [&mut]T {
    past := rangeEnd(slice.len(), start, end, toEnd, inclusive)
    data := partsOf(&*slice).data
    first := unsafe { data.add(start) }
    sliceOfMut(slice, first, past - start)
}

/// `&text[a..b]`, by bytes, on the boundaries of chars.
#[lang(strRange)]
pub(crate) strRange(text &str, start uint, end uint, toEnd bool, inclusive bool) &str {
    bytes := <&[..]u8>.(text)
    past := rangeEnd(bytes.len(), start, end, toEnd, inclusive)
    if !boundary(bytes, start) || !boundary(bytes, past) {
        panic("not on a char boundary")
    }
    part := sliceRange(bytes, start, past, false, false)
    unsafe { Ptr.from(&part).cast<&str>().read() }
}

/// Whether a char starts at `at`, or the text ends there: the bytes after the first of a char are
/// `0b10xxxxxx`.
boundary(bytes [&]u8, at uint) bool => at == bytes.len() || bytes[at] < 0x80 || bytes[at] >= 0xC0

/// What a dropped `[N]T` still holds, as `Remaining` is for an array on the heap, but it frees nothing: the
/// memory is that of the array.
struct InPlace<T>(data PtrMut<T>, at uint, length uint)

InPlace<T>::{
    dropElements(&mut this) {
        for this.at < this.length {
            index := this.at
            this.at += 1
            drop(unsafe { this.data.add(index).read() })
        }
    }

    impl Drop drop(&mut this) {
        this.dropElements()
    }
}

/// Drops what a `[N]T` holds, in index order.
#[lang(dropSlice)]
pub(crate) dropSlice<T>(slice [&mut]T) {
    parts := partsOf(&*slice)
    mut rest := InPlace(data: parts.data, at: 0uint, length: parts.length)
    rest.dropElements()
}

/// The elements of a slice, from the front.
pub struct SliceItems<T>&(items [&]T, at uint)

SliceItems<T>::impl const Iterator {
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

SliceItemsMut<T>::impl const Iterator {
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
pub(crate) const sliceIter<T>(slice [&]T) SliceItems<T>& => SliceItems(items: slice, at: 0)

/// What `for x in s` loops over for a `[&mut]T`.
#[lang(sliceIterMut)]
pub(crate) const sliceIterMut<T>(slice [&mut]T) SliceItemsMut<T>& {
    parts := partsOf(&*slice)
    SliceItemsMut(borrowed: &*slice, data: parts.data, at: 0, length: parts.length)
}

// `==` and `!=` of slices (GRAMMAR 5.14)
<T: PartialEq> [..]T::impl PartialEq {
    eq(&this, other &[..]T) bool {
        if this.len() != other.len() {
            return false
        }
        for index in 0uint..this.len() {
            if this[index] != other[index] {
                return false
            }
        }
        true
    }
}
