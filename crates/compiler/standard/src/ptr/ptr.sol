// std.ptr (GRAMMAR 5.31): unowned, unchecked pointers, one word each, as in C. Making one is safe, using one is not.
// `read`, `write`, `from`, `asRef` and `asMut` are built into the compiler, so their bodies are placeholders; the
// rest is sol.

pub type Ptr<T> := distinct uint
pub type PtrMut<T> := distinct uint

Ptr<T>::{
    impl AutoCopy {}

    /// The address of what `value` refers to.
    pub from(value &T) Ptr<T> => todo()

    /// A copy of what the pointer points at.
    pub unsafe read(this) T => todo()

    /// A reference to what the pointer points at.
    pub unsafe asRef(this) &T => todo()

    /// The pointer `count` values further on.
    pub add(this, count uint) Ptr<T> => Ptr<T>.(uint.(this) + count * sizeOf<T>())

    /// The same address as a pointer to another type.
    pub cast<U>(this) Ptr<U> => Ptr<U>.(uint.(this))
}

PtrMut<T>::{
    impl AutoCopy {}

    /// The address of what `value` refers to.
    pub from(value &mut T) PtrMut<T> => todo()

    /// A copy of what the pointer points at.
    pub unsafe read(this) T => todo()

    /// Puts `value` where the pointer points; what was there is not dropped.
    pub unsafe write(this, value T) => todo()

    /// A reference to what the pointer points at.
    pub unsafe asRef(this) &T => todo()

    /// A reference through which what the pointer points at can be changed.
    pub unsafe asMut(this) &mut T => todo()

    /// The pointer `count` values further on.
    pub add(this, count uint) PtrMut<T> => PtrMut<T>.(uint.(this) + count * sizeOf<T>())

    /// The same address as a pointer to another type.
    pub cast<U>(this) PtrMut<U> => PtrMut<U>.(uint.(this))
}
