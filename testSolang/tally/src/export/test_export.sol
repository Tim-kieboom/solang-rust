// The harness hands each test a fresh temporary `Dir` (GRAMMAR 11.5): no real file system is touched.

import crate.{ledger.{AccountId, Entry, Ledger, Line}, money.Money}

books() Ledger {
    mut ledger := Ledger.make()
    ledger.open(AccountId.(2), "sales".copy)
    ledger.open(AccountId.(1), "cash".copy)
    sale := Entry.make([dyn]Line.[
        Line(account: AccountId.(1), amount: Money.of(500, .Eur)),
        Line(account: AccountId.(2), amount: Money.of(-500, .Eur)),
    ], "coffee".copy).Err{panic}
    ledger.post(sale).Err{panic}
    ledger
}

#[test]
writesSortedBalances(dir Dir) {
    CsvExport.make(dir.clone()).balances(&books(), .Eur).Err{panic}
    assertEq(dir.read("balances-EUR.csv").Err{panic}, "account,cents\n1,500\n2,-500\n")
}

#[test]
writesTheLatestMemo(dir Dir) {
    CsvExport.make(dir.clone()).latestMemo(&books()).Err{panic}
    assertEq(dir.read("latest.txt").Err{panic}, "coffee")
}

#[test]
#[shouldPanic]
latestMemoOfAnEmptyLedger(dir Dir) {
    CsvExport.make(dir).latestMemo(&Ledger.make())
}
