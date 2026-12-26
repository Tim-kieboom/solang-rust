// Ledger tests. `Entry` needs a hand-written generator: derived through `Entry.make`, nearly every
// random set of lines is unbalanced, and the test would stop with `TooManyRejects` naming `Entry` (C15).

import crate.money.{Cents, Money}

eur(cents Cents) Money => Money.of(cents, .Eur)

line(id u32, cents Cents) Line => Line(account: AccountId.(id), amount: eur(cents))

entry(lines [dyn]Line) Entry => Entry.make(lines, "test".copy).Err{panic}

books() Ledger {
    mut ledger := Ledger.make()
    ledger.open(AccountId.(1), "cash".copy)
    ledger.open(AccountId.(2), "sales".copy)
    ledger
}

// A balanced entry by construction: random lines, then one line that cancels their sum.
// Amounts stay small so that summing them cannot overflow. The invariants of `Entry` still check the result.
Entry::impl Arbitrary {
    arbitrary(g &mut Gen) This {
        mut lines := [dyn]Line.()
        mut total Cents := 0
        for _ in 0..g.range(1..=5) {
            cents := g.range(-1_000_000..=1_000_000)
            total += cents
            lines.push(line(g.range(1..=4), cents))
        }
        lines.push(line(g.range(1..=4), -total))
        Entry(lines:, memo: "generated".copy)
    }
}

#[test]
postMovesMoney() {
    mut ledger := books()
    ledger.post(entry([dyn]Line.[line(1, 500), line(2, -500)])).Err{panic}
    assertEq(ledger.balance(AccountId.(1)).None{ panic("no cash account") }.get(.Eur), 500)
    assertEq(ledger.entryCount(), 1)
}

#[test]
unbalancedEntryIsRefused() {
    assert(Entry.make([dyn]Line.[line(1, 500), line(2, -400)], "typo".copy) is Err(.Unbalanced))
}

#[test]
oneLineIsNotAnEntry() {
    assert(Entry.make([dyn]Line.[line(1, 0)], "alone".copy) is Err(.TooFewLines))
}

#[test]
unknownAccountChangesNothing() {
    mut ledger := books()
    fault := ledger.post(entry([dyn]Line.[line(1, 500), line(9, -500)])).Ok{ panic("posted to account 9") }
    assert(fault is .UnknownAccount(id:) && id == AccountId.(9))
    assertEq(ledger.entryCount(), 0)
}

#[test]
#[shouldPanic("requires !this.names.containsKey(&id)")]
openTwice() {
    mut ledger := books()
    ledger.open(AccountId.(1), "cash again".copy)
}

// The ledger is generated through its `pub` API (`make`, `open`, `post` in a random run), the
// entry by the impl above. Accounts 3 and 4 may not be open: then `post` fails, and its
// `ensures` checks that nothing changed.
#[property]
postIsAllOrNothing(mut ledger Ledger, e Entry) {
    ledger.post(e)
}
