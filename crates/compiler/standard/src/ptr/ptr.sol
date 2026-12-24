// std.ptr (GRAMMAR 5.31): unowned, unchecked pointers, one word each, as in C. Only `Ptr<u8>` is made so far, from
// a text. `PtrMut` and the methods are still to come.

pub type Ptr<T> := distinct uint
