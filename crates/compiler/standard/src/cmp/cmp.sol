// std.cmp (docs/PRELUDE.md 8): ordering and equality. `clamp` and `Reverse<T>` come when a mock needs them.


pub enum Ordering(
    Less,
    Equal,
    Greater,
)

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

#[implicit]
pub trait Eq: PartialEq {}

#[implicit]
pub trait Ord: Eq + PartialOrd {}

type HashNumber := u64

#[implicit]
pub trait Hash {}

#[inline]
pub max<T: PartialOrd>(a T, b T) T => if a > b {a} else {b}

#[inline]
pub min<T: PartialOrd>(a T, b T) T => if a < b {a} else {b}

int::impl PartialEq {
    #[inline] eq(&this, other &int) bool => *this == *other
}

i8::impl PartialEq {
    #[inline] eq(&this, other &i8) bool => *this == *other
}

i16::impl PartialEq {
    #[inline] eq(&this, other &i16) bool => *this == *other
}

i32::impl PartialEq {
    #[inline] eq(&this, other &i32) bool => *this == *other
}

i64::impl PartialEq {
    #[inline] eq(&this, other &i64) bool => *this == *other
}

i128::impl PartialEq {
    #[inline] eq(&this, other &i128) bool => *this == *other
}

uint::impl PartialEq {
    #[inline] eq(&this, other &uint) bool => *this == *other
}

u8::impl PartialEq {
    #[inline] eq(&this, other &u8) bool => *this == *other
}

u16::impl PartialEq {
    #[inline] eq(&this, other &u16) bool => *this == *other
}

u32::impl PartialEq {
    #[inline] eq(&this, other &u32) bool => *this == *other
}

u64::impl PartialEq {
    #[inline] eq(&this, other &u64) bool => *this == *other
}

u128::impl PartialEq {
    #[inline] eq(&this, other &u128) bool => *this == *other
}

f32::impl PartialEq {
    #[inline] eq(&this, other &f32) bool => *this == *other
}

f64::impl PartialEq {
    #[inline] eq(&this, other &f64) bool => *this == *other
}

bool::impl PartialEq {
    #[inline] eq(&this, other &bool) bool => *this == *other
}

char::impl PartialEq {
    #[inline] eq(&this, other &char) bool => *this == *other
}

int::impl PartialOrd {
    #[inline] partialCmp(&this, other &int) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

i8::impl PartialOrd {
    #[inline] partialCmp(&this, other &i8) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

i16::impl PartialOrd {
    #[inline] partialCmp(&this, other &i16) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

i32::impl PartialOrd {
    #[inline] partialCmp(&this, other &i32) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

i64::impl PartialOrd {
    #[inline] partialCmp(&this, other &i64) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

i128::impl PartialOrd {
    #[inline] partialCmp(&this, other &i128) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

uint::impl PartialOrd {
    #[inline] partialCmp(&this, other &uint) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

u8::impl PartialOrd {
    #[inline] partialCmp(&this, other &u8) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

u16::impl PartialOrd {
    #[inline] partialCmp(&this, other &u16) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

u32::impl PartialOrd {
    #[inline] partialCmp(&this, other &u32) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

u64::impl PartialOrd {
    #[inline] partialCmp(&this, other &u64) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

u128::impl PartialOrd {
    #[inline] partialCmp(&this, other &u128) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

f32::impl PartialOrd {
    #[inline] partialCmp(&this, other &f32) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

f64::impl PartialOrd {
    #[inline] partialCmp(&this, other &f64) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}

char::impl PartialOrd {
    #[inline] partialCmp(&this, other &char) ?Ordering =>
        if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
}
