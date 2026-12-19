//! Slice and array types (GRAMMAR 3.3): every spelling and the unsized pointee `..`.

arrays(
    fixed [3]int,
    inferred [_]int,
    owned []int,
    shared [&]int,
    mutable [&mut]int,
    growable [dyn]int,
    nested [dyn][dyn]int,
) {}
