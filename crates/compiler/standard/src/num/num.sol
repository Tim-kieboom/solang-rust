// std.num (docs/PRELUDE.md 4): what the numbers have. The impls are in `impls.sol`.

/// The largest value of a type.
pub trait MaxValue {
    const MAX This
}

/// The smallest value of a type: for a float, the negative of the largest.
pub trait MinValue {
    const MIN This
}
