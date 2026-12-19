//! Traits (GRAMMAR 2.9): required and default methods, associated items, inheritance and generics.

trait Describe {
    name(&this) str
    describe(&this) str => "no description"
}

// inheritance and an empty body
pub trait Fault: Display + Debug { kind(&this) Kind }
pub trait ArrayCtor<T>: IntoIterator<T> + Len {}

// associated types and constants
trait Stream {
    type Item
    type Output := int
    type Bounded: Display + Clone
    const LIMIT uint => 10
    const CAPACITY uint
    next(&mut this) ?This.Item
}

trait Convert<T> where T: Copy { into(this) T }
trait Mapper<T>: Clone where T: Copy {
    apply<F: Fn(T) T>(&this, function F) T
}

// unsafe trait
unsafe trait Marker {}

// every method form
trait Forms {
    first(&this)
    second(&mut this, a int) int
    third(mut this, a int = 1) int
    const fourth(a int) int => a
    fifth<T>(&this, value T) T where T: Clone => value
    sixth() This
}
