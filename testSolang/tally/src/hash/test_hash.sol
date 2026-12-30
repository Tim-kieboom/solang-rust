import crate.{ledger.{AccountId, Entry, Line}, money.Money}

#[test]
emptyInputIsTheOffset() {
    assertEq(fnv1a(b""), OFFSET)
}

#[test]
knownVector() {
    assertEq(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c)       // the published FNV-1a 64-bit value for "a"
}

#[test]
equalEntriesHashEqual() {
    e := Entry.make([dyn]Line.[
        Line(account: AccountId.(1), amount: Money.of(500, .Eur)),
        Line(account: AccountId.(2), amount: Money.of(-500, .Eur)),
    ], "coffee".copy).Err{panic}
    assertEq(fingerprint(&e), fingerprint(&e.clone()))
}
