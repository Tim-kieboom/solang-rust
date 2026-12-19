//! Generic parameters and bounds (GRAMMAR 3): defaults, const generics, `This` bounds, `?Sized`.

defaulted<T = none, U: Display = int>(a T, b U) {}
constants<const N uint, const M uint>(a [N]int, b [M]int) {}
mixed<'a, T: 'a, const N uint>(a &'a [N]T) {}

// bounds on constructors: `T: This.()` has a default constructor, `T: This.(U)` casts from U
defaultConstructor<T: This.()>() T => T.()
castFrom<T: This.(U), U>(from U) T => T.(from)

// where clauses: lifetimes, `This` and the one maybe-bound
whereForms<T, U>(a T, b U)
where
    T: Display + Clone,
    U: Fn(T) T + 'static,
{
}
unsizedBound<T: ?Sized>(value &T) {}
whereSized<T>(value &T) where This: Sized, T: ?Sized {}

// generic arguments at the use side: lifetimes first, associated types, integers
uses(
    a Entry<'a, int>,
    b Iterator<Item = int>,
    c Matrix<3, 4>,
    d Map<str, List<Matrix<2, 2>>>,
) {}
