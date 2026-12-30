// Each test takes an `Fs` from the harness: an empty file system in memory, its own per test (GRAMMAR 11.5).
// No real file is touched.

import (
    crate.{ledger.{AccountId, Entry, Ledger, Line}, money.Money}
    std.fs.Fs
)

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
writesSortedBalances(fs Fs) {
    CsvExport.make(fs.clone(), "out".copy).balances(&books(), .Eur).Err{panic}
    assertEq(fs.readToString("out/balances-EUR.csv").Err{panic}, "account,cents\n1,500\n2,-500\n")
}

#[test]
writesTheLatestMemo(fs Fs) {
    CsvExport.make(fs.clone(), "out".copy).latestMemo(&books()).Err{panic}
    assertEq(fs.readToString("out/latest.txt").Err{panic}, "coffee")
}

#[test]
#[shouldPanic]
latestMemoOfAnEmptyLedger(fs Fs) {
    CsvExport.make(fs, "out".copy).latestMemo(&Ledger.make())
}
