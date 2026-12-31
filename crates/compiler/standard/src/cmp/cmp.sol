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

#[implicit]
pub trait Hash: Eq {}

#[inline]
pub max<T: PartialOrd>(a T, b T) T => if a > b {a} else {b}

#[inline]
pub min<T: PartialOrd>(a T, b T) T => if a < b {a} else {b}
