// The ledger: accounts, balanced entries, and the balances they add up to.
//
// `Totals` never stores a zero, an `Entry` sums to zero, and the balances of a `Ledger` sum to zero.
// Private fields keep it so: `Entry.make` and `Ledger.post` are the only ways in from outside the package.

import (
    crate.{money.{Cents, Currency, Money}, combine.Combine}
    std.fmt.FmtRes
)

pub type AccountId := distinct pub u32

AccountId::impl AutoClone {}

// Amounts per currency. A missing currency is zero, so zeros are never stored: then two equal
// totals are equal maps, and `==` means what it says.
pub struct Totals(
    byCurrency Map<Currency, Cents>,
)

Totals::{
    pub empty() This => This(byCurrency: Map.())

    pub get(&this, c Currency) Cents => this.byCurrency.get(&c).Some{*it}.else{0}

    pub isZero(&this) bool => this.byCurrency.isEmpty()

    // Adds `m`; `false` (and nothing changed) when the sum does not fit.
    pub add(&mut this, m Money) bool {
        sum := this.get(m.currency).checkedAdd(m.cents).None{ return false }
        if sum == 0 {
            this.byCurrency.remove(&m.currency)
        } else {
            this.byCurrency.insert(m.currency, sum)
        }
        true
    }
}

Totals::impl Combine {
    unit() This => This.empty()

    combine(&this, other &This) ?This {
        mut out := this.copy
        for currency, cents in &other.byCurrency {
            if !out.add(Money.of(*cents, *currency)) { return None }
        }
        Some(out)
    }
}

// One posting: money into (positive) or out of (negative) an account.
pub struct Line(
    pub account AccountId,
    pub amount Money,
)::impl AutoClone{}

pub enum EntryFault(
    TooFewLines,
    Unbalanced,
    Overflow,
)::impl Display fmt(&this, f &mut Formatter&) FmtRes => f.pad(match this {
    .TooFewLines => "an entry needs two lines or more",
    .Unbalanced => "the lines of an entry do not sum to zero",
    .Overflow => "the lines of an entry overflow",
})

// A balanced set of lines. Private fields: `make` is the only way in from outside the package.
pub struct Entry(
    lines [dyn]Line,                                    // private, read through the getter of the same name (O180)
    pub memo str,
)

Entry::{
    pub make(lines [dyn]Line, memo str) Res<Entry, EntryFault> {
        if lines.len() < 2 { return Err(.TooFewLines) }
        totals := sumOf(&lines).None{ return Err(.Overflow) }
        if !totals.isZero() { return Err(.Unbalanced) }
        Ok(Entry(lines:, memo:))
    }

    pub const lines(&this) [&]Line => &this.lines
}

sumOf(lines [&]Line) ?Totals {
    mut sum := Totals.empty()
    for line in lines {
        if !sum.add(line.amount) { return None }
    }
    Some(sum)
}

pub enum PostFault(
    UnknownAccount(id AccountId),
    Overflow(account AccountId),
)::impl Display fmt(&this, f &mut Formatter&) FmtRes => f.pad(&match this {
    .UnknownAccount(id:) => f"account {u32.(*id)} is not open",
    .Overflow(account:) => f"the balance of account {u32.(*account)} overflows",
})

pub struct Ledger(
    names Map<AccountId, str>,
    balances Map<AccountId, Totals>,
    entries [dyn]Entry,
)

Ledger::{
    pub make() This => This(names: Map.(), balances: Map.(), entries: [dyn]Entry.())

    // Opening an account twice is a bug of the caller: a panic.
    pub open(&mut this, id AccountId, name str) {
        if this.names.contains(&id) { panic(f"account {u32.(id)} is open already") }
        this.names.insert(id, name)
        this.balances.insert(id, Totals.empty());
    }

    pub balance(&this, id AccountId) ?Totals => this.balances.get(&id)->Some{it.copy}                  // `->`: maps the payload (5.8)

    pub entryCount(&this) uint => this.entries.len()

    pub entries(&this) [&]Entry => &this.entries

    pub balances(&this) &Map<AccountId, Totals> => &this.balances

    // Posts an entry, all or nothing.
    pub post(&mut this, entry Entry) Res<none, PostFault> {
        for line in entry.lines() {
            if !this.names.contains(&line.account) { return Err(.UnknownAccount(id: line.account)) }
        }
        mut next := this.balances.copy                   // work on a copy: a fault halfway changes nothing
        for line in entry.lines() {
            totals := next.getMut(&line.account).None{ unreachable("every account was checked above") }
            if !totals.add(line.amount) { return Err(.Overflow(account: line.account)) }
        }
        this.balances = next
        this.entries.push(entry)
        Ok
    }
}
