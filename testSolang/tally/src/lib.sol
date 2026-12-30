//! tally: a small double-entry ledger that uses the capabilities of GRAMMAR section 11 (O178).
//! The version with contracts (section 10) and strictness levels (section 12) is the hidden
//! package `.tally-contracts`, frozen until those proposals are taken up again.
//!
//! Every entry is balanced: per currency, the amounts of its lines sum to zero, so the
//! balances of all accounts together are always zero.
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
