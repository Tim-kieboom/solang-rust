//! Traits (GRAMMAR 2.9): required and default methods, associated items, inheritance and generics.

trait Describe {
    name(&this) str
    describe(&this) str => "no description"
}

// every method form
trait Forms {
    first(&this)
    second(&mut this, a int) int
    const fourth(a int) int => a
    fifth<T>(&this, value T) T where T: Clone => value
    sixth() This
}
