//! tally: a small double-entry ledger, written to try the proposals in GRAMMAR sections 10 to 12:
//! contracts and laws, capabilities, and strictness levels.
//!
//! Every entry is balanced: per currency, the amounts of its lines sum to zero, so the
//! balances of all accounts together are always zero.
//!
//! Each package states its strictness level on the first line of its files (section 12); the crate's floor is `relaxed`:
//!
//! | package | level | why |
//! |---|---|---|
//! | `money`, `hash` | `critical` | arithmetic on money and hashes: every overflow is a decision |
//! | `ledger` | `careful` | no hidden panics, release builds never wrap |
//! | `period`, `combine` | `standard` | plain library code |
//! | `export`, the root | `relaxed` | glue around a file |
//!
//! ```sol
//! # import crate.{Ledger, Entry, Line, AccountId, Money}
//! mut books := Ledger.make()
//! books.open(AccountId.(1), "cash".copy)
//! books.open(AccountId.(2), "sales".copy)
//! sale := Entry.make([dyn]Line.[
//!     Line(account: AccountId.(1), amount: Money.of(1250, .Eur)),
//!     Line(account: AccountId.(2), amount: Money.of(-1250, .Eur)),
//! ], "coffee".copy).Err{panic}
//! books.post(sale).Err{panic}
//! ```

pub import .money.{Cents, Currency, Money, Parts, split}
pub import .combine.Combine
pub import .period.{Day, Period, PeriodSet}
pub import .ledger.{AccountId, Entry, EntryFault, Ledger, Line, PostFault, Totals}
pub import .hash.{fingerprint, fnv1a}
pub import .export.CsvExport
