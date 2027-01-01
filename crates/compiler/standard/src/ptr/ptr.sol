// std.ptr (GRAMMAR 5.31): unowned, unchecked pointers, one word each, as in C. Making one is safe, using one is not.
// `read`, `write`, `from`, `asRefIn`, `asMutIn` and `asStatic` are built into the compiler, so their bodies are placeholders; the
// rest is sol.

#[lang(Ptr)]
pub type Ptr<T> := distinct uint
#[lang(PtrMut)]
pub type PtrMut<T> := distinct uint

Ptr<T>::{
    impl Clone {}
    impl AutoClone {}

    pub const nullptr() This => This.(0)

    /// The address of what `value` refers to.
    pub from(value &T) This => todo()

    /// A copy of what the pointer points at.
    pub unsafe read(this) T => todo()

    /// A reference to what the pointer points at, which lives as long as `anchor`: a reference to what keeps
    /// the memory alive.
    pub unsafe asRefIn<O>(this, anchor &'a O) &'a T => todo()

    /// A reference to memory that is never freed.
    pub unsafe asStatic(this) &'static T => todo()

    /// The pointer `count` values further on.
    pub add(this, count uint) Ptr<T> => Ptr<T>.(uint.(this) + count * sizeOf<T>())

    /// The same address as a pointer to another type.
    pub cast<U>(this) Ptr<U> => Ptr<U>.(uint.(this))
}

PtrMut<T>::{
    impl Clone {}
    impl AutoClone {}

    pub const nullptr() This => This.(0)
    
    /// The address of what `value` refers to.
    pub from(value &mut T) This => todo()

    /// A copy of what the pointer points at.
    pub unsafe read(this) T => todo()

    /// Puts `value` where the pointer points; what was there is not dropped.
    pub unsafe write(this, value T) => todo()

    /// A reference to what the pointer points at, which lives as long as `anchor`: a reference to what keeps
    /// the memory alive.
    pub unsafe asRefIn<O>(this, anchor &'a O) &'a T => todo()

    /// A reference to memory that is never freed.
    pub unsafe asStatic(this) &'static T => todo()

    /// A reference through which what the pointer points at can be changed; `anchor` is borrowed mutably as
    /// long as it lives.
    pub unsafe asMutIn<O>(this, anchor &'a mut O) &'a mut T => todo()

    /// `asMutIn` for an anchor that holds the `&mut` as a `&`: what lends each element of a borrowed array
    /// once. The author promises that nothing else refers to the value while the result lives.
    pub(crate) unsafe asMutOnce<O>(this, anchor &'a O) &'a mut T => todo()

    /// The pointer `count` values further on.
    pub add(this, count uint) This => PtrMut<T>.(uint.(this) + count * sizeOf<T>())

    /// The same address as a pointer to another type.
    pub cast<U>(this) PtrMut<U> => PtrMut<U>.(uint.(this))
}
