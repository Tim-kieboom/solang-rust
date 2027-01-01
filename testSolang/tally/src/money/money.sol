// Money in whole cents.

pub type Cents := i64

// How many ways a bill can be split. A limited type (2.10): the divisor in `split` is never zero.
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
    pub of(cents Cents, currency Currency) This => This(cents:, currency:)

    // `None` when the sum does not fit. Adding two currencies is a bug of the caller: a panic.
    pub add(&this, other Money) ?Money {
        if this.currency != other.currency { panic("Money.add: the currencies differ") }
        cents := this.cents.checkedAdd(other.cents)?
        Some(Money(cents:, currency: this.currency))
    }

    pub isZero(&this) bool => this.cents == 0
}

// Splits `total` into `parts` amounts that differ by at most one cent, larger ones first.
// No cent is created or lost.
pub split(total Cents, parts Parts) [dyn]Cents {
    if total < 0 { panic("split: the total is negative") }
    n := i64.(u32.(parts))                              // 1..=1000 by its type: never zero
    each := total / n
    extra := total % n                                  // the first `extra` parts get one cent more
    mut out := [dyn]Cents.()
    for i in 0..n {
        out.push(if i < extra {
            each + 1                                    // `extra > 0` means `n > 1`, so `each <= total / 2`: it fits
        } else {
            each
        })
    }
    out
}
