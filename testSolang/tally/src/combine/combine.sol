// Values that add up: totals per currency (`ledger.Totals`) and unions of periods (`period.PeriodSet`).
//
// An impl should have a unit that changes nothing and combine both ways alike; where sums are
// checked, the operation is partial, so associativity holds only where both groupings fit. The
// tests of each impl check this on examples.

pub trait Combine: Clone + Eq + Debug {
    // The value that changes nothing. A function, not `const UNIT This`: a constant cannot hold
    // a `Map` (5.29, `NotStaticData`).
    unit() This where This: Sized

    // `None` when the result does not fit (an amount overflowed).
    combine(&this, other &This) ?This where This: Sized
}
