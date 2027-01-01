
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.lossy(*this))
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.lossy(*this))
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.lossy(*this))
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.lossy(*this))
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.lossy(*this))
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

    impl Hash {
        hash(&this, hasher &mut Hasher) {
            hasher.write(u64.lossy(*this))
            hasher.write(u64.lossy(*this >> 64))
        }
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.lossy(*this))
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.(*this))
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.(*this))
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.(*this))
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(*this)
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

    impl Hash {
        hash(&this, hasher &mut Hasher) {
            hasher.write(u64.lossy(*this))
            hasher.write(u64.lossy(*this >> 64))
        }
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(if *this { 1 } else { 0 })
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

    impl Hash {
        hash(&this, hasher &mut Hasher) => hasher.write(u64.(u32.(*this)))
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

    // a text compares with a view of one too
    impl PartialEq<&str> {
        eq(&this, other &&str) bool => this.eq(*other)
    }

    impl Hash {
        hash(&this, hasher &mut Hasher) {
            // the length first, so that `("ab", "c")` and `("a", "bc")` differ
            hasher.write(u64.lossy(this.len()))
            bytes := Ptr<u8>.(this)
            mut index := 0uint
            for index < this.len() {
                hasher.write(u64.(unsafe { bytes.add(index).read() }))
                index += 1
            }
        }
    }
}

DynArray<T>::{
    impl Eq where T: Eq {}
    
    impl PartialEq where T: PartialEq {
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
    
    impl Hash where T: Hash {
        hash(&this, hasher &mut Hasher) {
            hasher.write(u64.lossy(this.len()))
            mut index := 0uint
            for index < this.len() {
                this[index].hash(hasher)
                index += 1
            }
        }
    }
}

// what has no parts, or compares whole
int::impl(Clone, Eq, Ord) {}
i8::impl(Clone, Eq, Ord) {}
i16::impl(Clone, Eq, Ord) {}
i32::impl(Clone, Eq, Ord) {}
i64::impl(Clone, Eq, Ord) {}
i128::impl(Clone, Eq, Ord) {}
uint::impl(Clone, Eq, Ord) {}
u8::impl(Clone, Eq, Ord) {}
u16::impl(Clone, Eq, Ord) {}
u32::impl(Clone, Eq, Ord) {}
u64::impl(Clone, Eq, Ord) {}
u128::impl(Clone, Eq, Ord) {}
bool::impl(Clone, Eq) {}
char::impl(Clone, Eq, Ord) {}
str::impl Eq {}
f32::impl Clone {}
f64::impl Clone {}