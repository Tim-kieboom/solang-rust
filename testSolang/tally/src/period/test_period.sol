import crate.combine.Combine                          // `unit` and `combine` are the trait's: imports are per file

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

#[test]
insertKeepsTheOldDays() {
    mut set := PeriodSet.empty()
    set.insert(period(1, 3))
    before := set.copy
    set.insert(period(2, 6))
    assert(before.isSubsetOf(&set) && set.covers(&period(2, 6)))
    assertEq(set.dayCount(), 5)
}

#[test]
containsAgreesWithAScan() {
    mut set := PeriodSet.empty()
    set.insert(period(1, 3))
    set.insert(period(10, 12))
    for d in [dyn]Day.[0, 1, 2, 3, 9, 10, 11, 12] {
        assertEq(set.contains(d), set.periods().iter().any(Fn{p => p.contains(d)}))
    }
}

#[test]
combineIsAUnion() {
    mut a := PeriodSet.empty()
    a.insert(period(1, 3))
    mut b := PeriodSet.empty()
    b.insert(period(2, 5))
    assertEq(a.combine(&PeriodSet.unit()), Some(a.copy))
    assertEq(a.combine(&b), b.combine(&a))
}
