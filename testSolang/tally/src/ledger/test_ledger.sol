// Helpers are `lineOf` and `entryOf`: `line` and `entry` are locals of `ledger.sol`, same package (ShadowedName).

import crate.{money.{Cents, Money}, combine.Combine}

eur(cents Cents) Money => Money.of(cents, .Eur)

lineOf(id u32, cents Cents) Line => Line(account: AccountId.(id), amount: eur(cents))

entryOf(lines [dyn]Line) Entry => Entry.make(lines, "test".copy).Err{panic}

books() Ledger {
    mut ledger := Ledger.make()
    ledger.open(AccountId.(1), "cash".copy)
    ledger.open(AccountId.(2), "sales".copy)
    ledger
}

totalsOf(cents Cents) Totals {
    mut t := Totals.empty()
    assert(t.add(eur(cents)))
    t
}

#[test]
postMovesMoney() {
    mut ledger := books()
    ledger.post(entryOf([dyn]Line.[lineOf(1, 500), lineOf(2, -500)])).Err{panic}
    assertEq(ledger.balance(AccountId.(1)).None{ panic("no cash account") }.get(.Eur), 500)
    assertEq(ledger.entryCount(), 1)
}

#[test]
unbalancedEntryIsRefused() {
    assert(Entry.make([dyn]Line.[lineOf(1, 500), lineOf(2, -400)], "typo".copy) is Err(.Unbalanced))
}

#[test]
oneLineIsNotAnEntry() {
    assert(Entry.make([dyn]Line.[lineOf(1, 0)], "alone".copy) is Err(.TooFewLines))
}

#[test]
unknownAccountChangesNothing() {
    mut ledger := books()
    fault := ledger.post(entryOf([dyn]Line.[lineOf(1, 500), lineOf(9, -500)])).Ok{ panic("posted to account 9") }
    assert(fault is .UnknownAccount(id:) && id == AccountId.(9))
    assertEq(ledger.entryCount(), 0)
    assert(ledger.balance(AccountId.(1)).None{ panic("no cash account") }.isZero())
}

#[test]
#[shouldPanic("account 1 is open already")]
openTwice() {
    mut ledger := books()
    ledger.open(AccountId.(1), "cash again".copy)
}

#[test]
balancesSumToZero() {
    mut ledger := books()
    ledger.post(entryOf([dyn]Line.[lineOf(1, 500), lineOf(2, -500)])).Err{panic}
    ledger.post(entryOf([dyn]Line.[lineOf(2, 120), lineOf(1, -120)])).Err{panic}
    mut sum := Totals.unit()
    for _, totals in ledger.balances() {
        sum = sum.combine(totals).None{ panic("the balances overflow") }
    }
    assert(sum.isZero())
}

#[test]
totalsCombineWithAUnitBothWays() {
    a := totalsOf(500)
    b := totalsOf(-200)
    assertEq(Totals.unit().combine(&a), Some(a.copy))
    assertEq(a.combine(&Totals.unit()), Some(a.copy))
    assertEq(a.combine(&b), b.combine(&a))
}
