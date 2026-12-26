// A black-box test: only the `pub` items of the crate, through the re-exports of `lib.sol`.

import crate.{AccountId, Currency, Entry, Ledger, Line, Money, Parts, Period, PeriodSet, split}

#[test]
splitABill() {
    shares := split(1000, Parts.tryFrom(3).None{panic})
    assertEq(shares.iter().sum(), 1000)
}

#[test]
monthOfSales() {
    mut ledger := Ledger.make()
    ledger.open(AccountId.(1), "cash".copy)
    ledger.open(AccountId.(2), "sales".copy)
    for day in 1..=30 {
        sale := Entry.make([dyn]Line.[
            Line(account: AccountId.(1), amount: Money.of(day * 100, .Eur)),
            Line(account: AccountId.(2), amount: Money.of(-day * 100, .Eur)),
        ], f"day {day}").Err{panic}
        ledger.post(sale).Err{panic}
    }
    assertEq(ledger.balance(AccountId.(1)).None{panic}.get(Currency.Eur), 46_500)
}

// Outside `period`, `Period(start: 9, end: 1)` is `InvariantLiteral` (C11), though the fields are `pub`.
// The constructor is the way in, and it refuses an empty or backwards period.
#[test]
backwardsPeriodIsRefused() {
    assert(Period.make(9, 1) is None)
    mut set := PeriodSet.empty()
    set.insert(Period.make(1, 9).None{panic})
    assert(set.contains(4) && !set.contains(9))
}
