// Not `parts`: a helper with that name would be hidden by `split`'s parameter (ShadowedName).
partsOf(n u32) Parts => Parts.tryFrom(n).None{ panic(f"bad part count {n}") }

#[test]
splitsWithTheRemainderFirst() {
    assertEq(split(100, partsOf(3)), [dyn]Cents.[34, 33, 33])
}

#[test]
splitsZero() {
    assertEq(split(0, partsOf(2)), [dyn]Cents.[0, 0])
}

#[test]
splitKeepsEveryCent() {
    for total in [dyn]Cents.[0, 1, 99, 100, 1001] {
        assertEq(split(total, partsOf(7)).iter().sum(), total)
    }
}

#[test]
#[shouldPanic("split: the total is negative")]
negativeTotal() {
    _ := split(-1, partsOf(2))
}

#[test]
#[shouldPanic("Money.add: the currencies differ")]
mixedCurrencies() {
    _ := Money.of(1, .Eur).add(Money.of(1, .Usd))
}

#[test]
addIsCheckedNearTheEnd() {
    assertEq(Money.of(1, .Eur).add(Money.of(2, .Eur)), Some(Money.of(3, .Eur)))
    assert(Money.of(i64.MAX, .Eur).add(Money.of(1, .Eur)) is None)
}
