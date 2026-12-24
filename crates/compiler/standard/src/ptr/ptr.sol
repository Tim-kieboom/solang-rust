// std.ptr (GRAMMAR 5.31): unowned, unchecked pointers. Until generics, the compiler knows `Ptr<u8>` itself and
// the type written here is not what it holds. `PtrMut` and the methods are still to come.

pub type Ptr<T> := distinct uint
