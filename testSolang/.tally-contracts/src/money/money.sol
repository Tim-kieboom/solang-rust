#![strict(critical)]
// Money in whole cents.
//
// This package is `critical` (GRAMMAR 12.3): every `+ - *` on integers says what happens on overflow
// unless a proving rule (12.4) shows it cannot, nothing panics without a message, loops are bounded,
// lints are errors, and every `pub` function has a contract (section 10) unless it is a `const` one-liner (12.7).

pub type Cents := i64

// How many ways a bill can be split. The upper bound came from the property test:
// `u32 limit 1..` let the generator ask for four billion parts (GRAMMAR 10.6, C15).
pub type Parts := u32 limit 1..=1000

pub enum Currency as &str (
    Eur = "EUR",
    Usd = "USD",
)::impl AutoClone{}

pub struct Money(
    pub cents Cents,
    pub currency Currency,
)::impl AutoClone{}

Money::{
    // A `const` function with an expression body is its own specification: `contracts` asks for nothing more (12.7).
    pub const of(cents Cents, currency Currency) This => This(cents:, currency:)

    // Checked with `+?` (12.4). The contract says it the same way: a plain `+` in an `ensures` is
    // `UnprovenOverflow` like anywhere else, and comparing two `?Cents` needs no `implies`.
    pub add(&this, other Money) ?Money
        requires this.currency == other.currency
        ensures result.Some{it.cents} == this.cents +? other.cents
        ensures result is Some(m) implies m.currency == this.currency
    {
        cents := (this.cents +? other.cents)?
        Some(Money(cents:, currency: this.currency))
    }

    pub const isZero(&this) bool => this.cents == 0
}

// Splits `total` into `parts` amounts that differ by at most one cent, larger ones first.
// No cent is created or lost.
pub split(total Cents, parts Parts) [dyn]Cents
    requires total >= 0
    ensures result.len() == uint.(u32.(parts))
    ensures result.iter().sum() == total
    ensures result.windows(2).all(Fn{w => w is [a, b] && (a == b || Some(*a) == *b +? 1)})      // no `w[0]`: `a[i]` is a hidden panic
{
    n := i64.(u32.(parts))                              // 1..=1000 by its type: the divisors below are proved non-zero (12.4, S16)
    each := total / n
    extra := total % n                                  // the first `extra` parts get one cent more
    mut out := [dyn]Cents.()
    for i in 0..n {                                     // a range with an end is `Finite` (12.5): no `limit`
        out.push(if i < extra {
            // `extra > 0` means `n > 1`, so `each <= total / 2` and this fits. The proving rules look at one
            // expression, never at the `if` around it, so the code has to say it (open in 12.4).
            (each +? 1).None{ unreachable("each < i64.MAX when there is a remainder") }
        } else {
            each
        })
    }
    out
}
