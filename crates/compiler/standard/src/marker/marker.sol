// std.marker: traits that only mark a type.

#[lang(Clone)]
#[implicit]
pub trait Clone {}

/// `.copy` is a bit copy, moves become copies. Explicit, never implicit (GRAMMAR 5.14).
#[lang(AutoCopy)]
pub trait AutoCopy {}

/// Types whose size is known. Every type parameter is `Sized` unless it says `?Sized` (GRAMMAR 5.18).
#[lang(Sized)]
pub trait Sized {}
