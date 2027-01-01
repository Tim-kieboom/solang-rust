import (
        crate.ffi.CSize
        crate.mem.{realloc, free, abort, drop, forget, sizeOf}
        crate.ptr.PtrMut
        crate.iter.Len
        crate.io.eprintln
        crate.panic.panic
)

/// What a `[]T` holds, whose `Drop` is the one of the array: the compiler names it where one is dropped.
#[lang(BoxedArray)]
pub struct BoxedArray<T>(data PtrMut<T>, length uint)::{
    
    /// `[]T.(list)` (GRAMMAR 5.15), which the compiler makes of this cast: the memory is cut to the elements,
    /// which are not copied one by one.
    pub This.(list [dyn]T) {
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
        This(data: data, length: length)
    }
    
    /// The array as `[&]T`, which `&xs` turns into where a slice is wanted.
    pub(crate) const asSlice(&this) [&]T => sliceOf(this, this.data, this.length)

    /// The array as `[&mut]T`.
    pub(crate) const asSliceMut(&mut this) [&mut]T {
        data := this.data
        length := this.length
        sliceOfMut(this, data, length)
    }
      
    pub unsafe asPtrMut(&this) PtrMut<T> => this.data 
    pub unsafe fromPtr(data PtrMut<T>, length uint) This {
        This(data:, length:)
    }
    
    /// `Remaining` frees the memory when it is dropped.
    impl Drop drop(&mut this) {
        mut rest := Remaining(data: this.data, at: 0uint, length: this.length)
        rest.dropElements()
    }
}

// `this.len()` is the built-in length here, as on `[..]T`
<T> []T::impl const Len len(&this) uint => this.len()
