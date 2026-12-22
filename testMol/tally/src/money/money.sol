// Money in whole cents.
//
// Contracts here are on plain functions: `requires` on a `pub` function stays on in release
// (GRAMMAR 10.3), `ensures` states the result and is checked in debug and test builds.

pub type Cents := i64

// How many ways a bill can be split. The upper bound came from the property test:
// `u32 limit 1..` let the generator ask for four billion parts (GRAMMAR 10.6, C15).
pub type Parts := u32 limit 1..=1000

pub enum Currency as &str (
    Eur = "EUR",
    Usd = "USD",
)::impl AutoCopy{}

pub struct Money(
    pub cents Cents,
    pub currency Currency,
)::impl AutoCopy{}

Money::{
    pub of(cents Cents, currency Currency) This => This(cents:, currency:)

    // Adds two amounts of one currency; `None` when the sum does not fit.
    // `implies` short-circuits like `||`: the sum in the `ensures` is only computed when it fits.
    pub add(&this, other Money) ?Money
        requires this.currency == other.currency
        ensures result is Some(m) implies m.cents == this.cents + other.cents && m.currency == this.currency
    {
        cents := this.cents.checkedAdd(other.cents)?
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
    ensures result.windows(2).all(Fn{w => w[0] >= w[1] && w[0] - w[1] <= 1})
{
    n := i64.(u32.(parts))
    each := total / n
    extra := total % n                                      // the first `extra` parts get one cent more
    mut out := [dyn]Cents.()
    for i in 0..n {
        out.push(if i < extra { each + 1 } else { each })
    }
    out
}
