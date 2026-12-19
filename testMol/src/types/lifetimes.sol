//! Lifetimes (GRAMMAR 3.1): declarations, bounds, uses, `'static` and `'_`.

// declarations come before type parameters
longest<'a>(a &'a str, b &'a str) &'a str => a
pick<'a, 'b: 'a>(a &'a int, b &'b int) &'a int => b
many<'a, 'b: 'a + 'c, 'c>(a &'a int) &'a int => a
bounded<'a, T: 'a + Display>(value &'a T) &'a T => value
wrapped<T: 'static>(value T) T => value
whereBounds<'a, 'b, T>(a &'a T, b &'b T) &'a T where 'b: 'a, T: 'a => a

// elision, `'static` and `'_`
first(list &[int]) &int => list[0]
fixed() &'static str => "sol"
anonymous(entry Entry<'_, int>, value &'_ int) {}

// types that hold references declare the lifetime
struct View<'a>(data &'a [u8], mutData [&'a mut]u8)
union Cursor<'a, T>(Start, At(&'a T), Span{from &'a T, to &'a T})
enum Slot<'a> (Taken, Free)
trait Reader<'a> { read(&'a this) &'a [u8] }
type Borrowed<'a> := &'a int

// a lifetime on a method block and on `this`
Entry<'a, T>::{
    orInsert(this, default T) &'a mut T => todo()
    peek(&'a this) &'a T => todo()
    shared<'b>(&'b mut this) &'b T => todo()
}

// a lifetime in a reference declaration
useLifetimes() {
    x &'a mut int := &mut y
    z Entry<'_, int> := entry()
    letter := 'a'
}
