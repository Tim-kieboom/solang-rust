#![strict(standard)]
// Values that add up: totals per currency (`ledger.Totals`) and unions of periods (`period.PeriodSet`).
//
// The laws are the point of this trait (GRAMMAR 10.5): `sol test` runs each of them as a property
// test against every impl in the crate, with generated values. Nobody writes those tests by hand.

pub trait Combine: Clone + Eq + Debug {
    // The value that changes nothing. A function, not `const UNIT This`: a constant cannot hold
    // a `Map` (5.29, `NotStaticData`).
    unit() This

    // `None` when the result does not fit (an amount overflowed).
    combine(&this, other &This) ?This

    law leftUnit(a This) {
        assertEq(This.unit().combine(&a), Some(a.clone()))
    }

    law rightUnit(a This) {
        assertEq(a.combine(&This.unit()), Some(a.clone()))
    }

    // With checked sums the operation is partial, and not in the same places for both groupings:
    // (MAX + 1) + -1 overflows where MAX + (1 + -1) does not. So the law compares only results that exist.
    law associative(a This, b This, c This) {
        left := a.combine(&b).andThen(Fn{ab => ab.combine(&c)})
        right := b.combine(&c).andThen(Fn{bc => a.combine(&bc)})
        assert((left is Some(_) && right is Some(_)) implies left == right)
    }

    law commutative(a This, b This) {
        assertEq(a.combine(&b), b.combine(&a))
    }
}
