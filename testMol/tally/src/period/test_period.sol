// `PeriodSet` has an invariant and private fields, so its generator is derived through its
// `pub` API (10.6): `PeriodSet.empty()` followed by a random run of `insert`s. Every generated set
// is valid by construction. `Period` is generated through `Period.make`, retrying on `None`.
//
// The `Combine` laws for `PeriodSet` run without being listed here.

period(start Day, end Day) Period => Period.make(start, end).None{ panic(f"empty period {start}..{end}") }

#[test]
mergesTouchingPeriods() {
    mut set := PeriodSet.empty()
    set.insert(period(1, 5))
    set.insert(period(5, 9))                                // adjacent: one period
    assertEq([dyn]Period.(set.periods()), [dyn]Period.[period(1, 9)])      // copy out: `assertEq` is generic, no reborrow coercion (O139)
}

#[test]
keepsGapsApart() {
    mut set := PeriodSet.empty()
    set.insert(period(10, 12))
    set.insert(period(1, 3))
    assertEq([dyn]Period.(set.periods()), [dyn]Period.[period(1, 3), period(10, 12)])
    assert(!set.contains(5))
}

#[test]
emptyPeriodIsRefused() {
    assert(Period.make(4, 4) is None)
}

// The `ensures` of `insert` (covers `p`, keeps the old days, adds at most `p.days()`) and the
// invariant are checked on every case.
#[property]
insertKeepsTheInvariant(mut set PeriodSet, p Period) {
    set.insert(p)
}

// `contains` is a binary search; its `ensures` compares it with a linear scan.
#[property]
containsAgreesWithAScan(set PeriodSet, d Day) {
    set.contains(d)
}
