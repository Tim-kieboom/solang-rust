// CSV export: glue code around files.
//
// It uses capabilities (GRAMMAR 11): an exporter can touch files only through the `Fs` it is handed, and
// tools show `CsvExport.make` and its methods as reaching `fs`. There is no `Dir` yet (11.2), so it keeps
// the folder it writes into as a path.

import (
    crate.{ledger.{AccountId, Ledger}, money.Currency}
    std.fs.Fs
    std.io.IoError
)

pub struct CsvExport(
    fs Fs,
    folder str,
)

CsvExport::{
    pub make(fs Fs, folder str) This => This(fs:, folder:)

    // `balances-EUR.csv`: one `account,cents` row per account, sorted by account (a `Map` has no order).
    pub balances(&this, ledger &Ledger, currency Currency) Res<none, IoError> {
        mut ids := [dyn]AccountId.()
        for id, _ in ledger.balances() { ids.push(*id) }
        ids.sort()
        mut out := StringBuilder.()
        out.push("account,cents\n")
        for id in ids {
            cents := ledger.balance(id).None{panic}.get(currency)          // a panic without a message is fine here
            out.push(f"{u32.(id)},{cents}\n")
        }
        this.fs.write(f"{this.folder}/balances-{<&str>.(currency)}.csv", out.build())
    }

    // `a[i]` panics on an empty ledger, and so does the `- 1` (it underflows). Both are fine for an
    // export that runs after posting.
    pub latestMemo(&this, ledger &Ledger) Res<none, IoError> {
        entries := ledger.entries()
        this.fs.write(f"{this.folder}/latest.txt", entries[entries.len() - 1].memo.clone())
    }
}
