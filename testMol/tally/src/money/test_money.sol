// Example tests pin a few cases; property tests let the contracts do the checking (GRAMMAR 10.6).
// `money` is `critical`, but test files are checked at `standard` at most (S14).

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

// A `pub` `requires` stays on in release, so this panics in every build (10.3).
#[test]
#[shouldPanic("requires total >= 0")]
negativeTotal() {
    split(-1, partsOf(2))
}

#[test]
#[shouldPanic("requires this.currency == other.currency")]
mixedCurrencies() {
    Money.of(1, .Eur).add(Money.of(1, .Usd))
}

// No assertion: the three `ensures` of `split` are the assertions. Negative totals fail the
// `requires` and are skipped, about half of the generated cases.
#[property]
splitKeepsEveryCent(total Cents, parts Parts) {
    split(total, parts)
}

// The `ensures` checks the sum whenever it fits; near `i64.MAX` the result is `None`.
#[property]
addMatchesCents(a Cents, b Cents) {
    Money.of(a, .Eur).add(Money.of(b, .Eur))
}
