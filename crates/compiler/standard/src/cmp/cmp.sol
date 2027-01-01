// std.cmp (docs/PRELUDE.md 8): ordering and equality. `clamp` and `Reverse<T>` come when a mock needs them.


pub enum Ordering(
    Less,
    Equal,
    Greater,
)

/// `==` and `!=` (GRAMMAR 5.15): both sides are taken by reference; `ne` defaults to `!eq`.
#[lang(PartialEq)]
#[implicit]
pub trait PartialEq<Right = This> {
    #[operator("==")]
    eq(&this, other &Right) bool {
        const match This.type {
            .Struct(info) => {
                const for field in info.fields() {
                    if get(this, field) != get(other, field) { return false }
                }
                return true
            },
            // the compiler writes it: reflection does not reach a payload
            .Enum(_) => unreachable(),
            _ => constPanic("only a struct or an enum has a generated `eq`: write it")
        }
    }

    #[inline] #[operator("!=")]
    ne(&this, other &Right) bool => !this.eq(other)
}

/// `<`, `<=`, `>` and `>=` (GRAMMAR 5.15): `partialCmp` gives `None` for values that cannot be compared (`NaN`).
/// Implicit for `distinct` types only: a struct or enum would get its declaration order (GRAMMAR 5.14).
#[lang(PartialOrd)]
#[implicit(distinct)]
pub trait PartialOrd<Right = This>: PartialEq<Right> {
    /// Generated for a struct: by the first field that differs, in the order they are written.
    partialCmp(&this, other &Right) ?Ordering {
        const match This.type {
            .Struct(info) => {
                const for field in info.fields() {
                    order := get(this, field).partialCmp(&get(other, field))
                    if !(order is Some(.Equal)) { return order }
                }
                return Some(.Equal)
            },
            _ => constPanic("only a struct has a generated `partialCmp`: write it")
        }
    }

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

#[implicit(distinct)]
pub trait Ord: Eq + PartialOrd {}

type HashNumber := u64

/// What a value is hashed into: `hash` feeds its parts in one by one, and `finish` gives their number.
pub struct Hasher(state u64)::{
    /// `Hasher.()`, with nothing fed in yet.
    pub This.() => This(state: 0xcbf29ce484222325)

    /// Feeds in `value`: a step of FNV-1a that takes all of its bytes at once.
    pub write(&mut this, value u64) {
        this.state = timesWrapped(this.state ^ value, 0x100000001b3)
    }

    /// The number of what was fed in. It is mixed once more, so that its low bits depend on all of them.
    pub finish(&this) u64 {
        mut mixed := timesWrapped(this.state ^ (this.state >> 30), 0xbf58476d1ce4e5b9)
        mixed = timesWrapped(mixed ^ (mixed >> 27), 0x94d049bb133111eb)
        mixed ^ (mixed >> 31)
    }
}

/// The low 64 bits of the product.
timesWrapped(left u64, right u64) u64 => u64.lossy(u128.(left) * u128.(right))

/// Feeds a value into a `Hasher` (GRAMMAR 5.14): values that are equal feed in the same.
#[lang(Hash)]
#[implicit]
pub trait Hash: Eq {
    /// Generated for a struct: each field in the order they are written.
    hash(&this, hasher &mut Hasher) {
        const match This.type {
            .Struct(info) => {
                const for field in info.fields() {
                    get(this, field).hash(hasher)
                }
            },
            // the compiler writes it: reflection does not reach a payload
            .Enum(_) => unreachable(),
            _ => constPanic("only a struct or an enum has a generated `hash`: write it")
        }
    }
}

#[inline]
pub max<T: PartialOrd>(a T, b T) T => if a > b {a} else {b}

#[inline]
pub min<T: PartialOrd>(a T, b T) T => if a < b {a} else {b}
