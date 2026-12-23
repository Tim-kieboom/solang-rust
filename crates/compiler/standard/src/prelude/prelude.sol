// the names every sol file sees without an import

import crate.cmp.Ordering

/// `==` and `!=` (GRAMMAR 5.15): both sides are taken by reference; `ne` defaults to `!eq`.
#[implicit]
pub trait PartialEq<Right = This> {
    #[operator("==")]
    eq(&this, other &Right) bool

    #[inline] #[operator("!=")]
    ne(&this, other &Right) bool => !this.eq(other)
}

/// `<`, `<=`, `>` and `>=` (GRAMMAR 5.15): `partialCmp` gives `None` for values that cannot be compared (`NaN`).
#[implicit]
pub trait PartialOrd<Right = This>: PartialEq<Right> {
    partialCmp(&this, other &Right) ?Ordering

    #[inline] #[operator("<")]
    lt(&this, other &Right) bool => this.partialCmp(other) is Some(.Less)

    #[inline] #[operator("<=")]
    le(&this, other &Right) bool => this.partialCmp(other) is Some(.Less | .Equal)

    #[inline] #[operator(">")]
    gt(&this, other &Right) bool => this.partialCmp(other) is Some(.Greater)

    #[inline] #[operator(">=")]
    ge(&this, other &Right) bool => this.partialCmp(other) is Some(.Greater | .Equal)
}

#[inline]
pub max<T: PartialOrd>(a T, b T) T => if a > b {a} else {b}

#[inline]
pub min<T: PartialOrd>(a T, b T) T => if a < b {a} else {b}