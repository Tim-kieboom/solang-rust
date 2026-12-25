//! Lifetimes (GRAMMAR 3.1): declarations, bounds, uses, `'static` and `'_`.

// a lifetime on a method block and on `this`
Entry<T>&'a::{
    orInsert(this, default T) &'a mut T => todo()
    peek(&'a this) &'a T => todo()
    shared(&'b mut this) &'b T => todo()
}

// a lifetime in a reference declaration
useLifetimes() {
    z Entry<int>&'_ := entry()
    letter := 'a'
}
