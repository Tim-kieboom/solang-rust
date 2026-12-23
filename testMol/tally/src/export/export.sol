// CSV export: glue code around files.
//
// No `#![strict(..)]`: this package stays at the crate's floor, `relaxed` (GRAMMAR 12.2). A panic on an
// empty ledger is acceptable here, and the checks of the stricter levels would be noise.
//
// It also uses capabilities (section 11): an exporter writes only into the `Dir` it is handed, and
// the `pub` type says so with `holds fs` (K3).

import crate.{ledger.{AccountId, Ledger}, money.Currency}

pub struct CsvExport(
    dir Dir,
) holds fs

CsvExport::{
    pub make(dir Dir) This => This(dir:)

    // `balances-EUR.csv`: one `account,cents` row per account, sorted by account (a `Map` has no order).
    pub balances(&this, ledger &Ledger, currency Currency) Res<none, IoFault> {
        mut ids := [dyn]AccountId.()
        for id, _ in ledger.balances() { ids.push(*id) }
        ids.sort()
        mut out := StringBuilder.()
        out.push("account,cents\n")
        for id in ids {
            cents := ledger.balance(id).None{panic}.get(currency)          // `relaxed`: a panic without a message is fine
            out.push(f"{u32.(id)},{cents}\n")
        }
        this.dir.write(f"balances-{<&str>.(currency)}.csv", out.build())
    }

    // `relaxed` allows what `careful` would reject: `a[i]` panics on an empty ledger, and so does
    // the `- 1` (it underflows). Both are fine for an export that runs after posting.
    pub latestMemo(&this, ledger &Ledger) Res<none, IoFault> {
        entries := ledger.entries()
        this.dir.write("latest.txt", entries[entries.len() - 1].memo.clone())
    }
}
