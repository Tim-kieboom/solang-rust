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

unsized(a &[..]int, b &mut [..]int, c Arc<[..]u8>, d Rc<[..]u8>, e Box<[..]u8>) {}
text(a str, b &str, c &mut str, d Arc<str..>, e Rc<str..>, f StringBuilder) {}
lifetimes<'a>(a [&'a]int, b [&'a mut]int, c &'a [..]int) {}
constLength<const N uint>(items [N]u8) [N]u8 => items
fixedOf(matrix [3][3]f64, pairs [2](int, int), optionals [4]?int) {}
