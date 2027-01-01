// std.marker: traits that only mark a type.

#[lang(Clone)]
#[implicit]
pub trait Clone {}

/// What `.copy` is of a value that owns something (GRAMMAR 5.6): the compiler writes it for each type.
#[lang(copyValue)]
pub copyValue<T: Clone>(value &T) T => unreachable()

/// `copyValue` of a `[dyn]T`.
#[lang(copyItems)]
pub copyItems<T: Clone>(items &[dyn]T) [dyn]T {
    mut copies := [dyn]T.[]
    for item in items {
        copies.push(copyValue(item))
    }
    copies
}

/// `.copy` is a bit copy, moves become copies. Explicit, never implicit (GRAMMAR 5.14).
#[lang(AutoClone)]
pub trait AutoClone: Clone {}

/// Types whose size is known. Every type parameter is `Sized` unless it says `?Sized` (GRAMMAR 5.18).
#[lang(Sized)]
pub trait Sized {}
