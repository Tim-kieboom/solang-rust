//! Lifetimes (GRAMMAR 3.1): declarations, bounds, uses, `'static` and `'_`.

// a lifetime on a method block and on `this`
Entry<'a, T>::{
    orInsert(this, default T) &'a mut T => todo()
    peek(&'a this) &'a T => todo()
    shared<'b>(&'b mut this) &'b T => todo()
}

// a lifetime in a reference declaration
useLifetimes() {
    z Entry<'_, int> := entry()
    letter := 'a'
}
