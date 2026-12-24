// std.marker: traits that only mark a type.

#[implicit]
pub trait Clone {}

/// `.copy` is a bit copy, moves become copies. Explicit, never implicit (GRAMMAR 5.14).
pub trait AutoCopy {}
