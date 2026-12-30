
import crate.ptr.Ptr
import crate.collections.DynArray


int::{
    impl PartialEq {
        #[inline] eq(&this, other &int) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &int) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

i8::{
    impl PartialEq {
        #[inline] eq(&this, other &i8) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &i8) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

i16::{
    impl PartialEq {
        #[inline] eq(&this, other &i16) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &i16) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

i32::{
    impl PartialEq {
        #[inline] eq(&this, other &i32) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &i32) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

i64::{
    impl PartialEq {
        #[inline] eq(&this, other &i64) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &i64) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

i128::{
    impl PartialEq {
        #[inline] eq(&this, other &i128) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &i128) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

uint::{
    impl PartialEq {
        #[inline] eq(&this, other &uint) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &uint) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

u8::{
    impl PartialEq {
        #[inline] eq(&this, other &u8) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &u8) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

u16::{
    impl PartialEq {
        #[inline] eq(&this, other &u16) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &u16) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

u32::{
    impl PartialEq {
        #[inline] eq(&this, other &u32) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &u32) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

u64::{
    impl PartialEq {
        #[inline] eq(&this, other &u64) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &u64) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

u128::{
    impl PartialEq {
        #[inline] eq(&this, other &u128) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &u128) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

f32::{
    impl PartialEq {
        #[inline] eq(&this, other &f32) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &f32) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

f64::{
    impl PartialEq {
        #[inline] eq(&this, other &f64) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &f64) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

bool::{
    impl PartialEq {
        #[inline] eq(&this, other &bool) bool => *this == *other
    }
}

char::{
    impl PartialEq {
        #[inline] eq(&this, other &char) bool => *this == *other
    }

    impl PartialOrd {
        #[inline] partialCmp(&this, other &char) ?Ordering =>
            if *this < *other { .Some(.Less) } else if *this == *other { .Some(.Equal) } else if *this > *other { .Some(.Greater) } else { .None }
    }
}

str::{
    impl PartialEq {
        eq(&this, other &str) bool {
            length := this.len()
            if length != other.len() {
                return false
            }
            left := Ptr<u8>.(this)
            right := Ptr<u8>.(other)
            mut index := 0uint
            for index < length {
                if unsafe { left.add(index).read() != right.add(index).read() } {
                    return false
                }
                index += 1
            }
            true
        }
    }
}

DynArray<T>::impl PartialEq where T: PartialEq {
    eq(&this, other &[dyn]T) bool {
        length := this.len()
        if length != other.len() {
            return false
        }
        mut index := 0uint
        for index < length {
            if this[index] != other[index] {
                return false
            }
            index += 1
        }
        true
    }
}

Option<T>::impl PartialEq where T: PartialEq {
    eq(&this, other &?T) bool => match this {
        .Some(left) => match other {
            .Some(right) => left.eq(right),
            .None => false,
        },
        .None => match other {
            .Some(_) => false,
            .None => true,
        },
    }
}

// what has no parts, or compares whole
Option<T>::impl Eq where T: Eq {}
int::impl(Clone, Eq, Hash, Ord) {}
i8::impl(Clone, Eq, Hash, Ord) {}
i16::impl(Clone, Eq, Hash, Ord) {}
i32::impl(Clone, Eq, Hash, Ord) {}
i64::impl(Clone, Eq, Hash, Ord) {}
i128::impl(Clone, Eq, Hash, Ord) {}
uint::impl(Clone, Eq, Hash, Ord) {}
u8::impl(Clone, Eq, Hash, Ord) {}
u16::impl(Clone, Eq, Hash, Ord) {}
u32::impl(Clone, Eq, Hash, Ord) {}
u64::impl(Clone, Eq, Hash, Ord) {}
u128::impl(Clone, Eq, Hash, Ord) {}
bool::impl(Clone, Eq, Hash) {}
char::impl(Clone, Eq, Hash, Ord) {}
f32::impl Clone {}
f64::impl Clone {}