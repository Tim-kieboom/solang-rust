#![strict(careful)]
// The ledger: accounts, balanced entries, and the balances they add up to.
//
// Three invariants stack up here: `Totals` never stores a zero, an `Entry` sums to zero, and the
// balances of a `Ledger` sum to zero. Each is checked when control leaves this package (GRAMMAR 10.4).
//
// This package is `careful` (12.3): no panic without a message, no `a[i]`, no unproven
// divisor, no lossy cast, lints are errors, and release builds panic on overflow instead of wrapping
// (the profile in `Sol.toml`, for the whole crate: S18). Plain `+` is still allowed: overflow is checked,
// not banned. Only the functions contracts and invariants call are `const` (`CouldBeConst` is a warning, S17).

import crate.{money.{Cents, Currency, Money}, combine.Combine}

pub type AccountId := distinct u32

// Amounts per currency. A missing currency is zero, so zeros are never stored: then two equal
// totals are equal maps, and the `==` in the `Combine` laws means what it says.
pub struct Totals(
    byCurrency Map<Currency, Cents>,
)
    invariant byCurrency.values().all(Fn{c => *c != 0})

Totals::{
    pub const empty() This => This(byCurrency: Map.())

    pub const get(&this, c Currency) Cents => this.byCurrency.get(&c).Some{*it}.else{0}

    pub const isZero(&this) bool => this.byCurrency.isEmpty()

    // Adds `m`; `false` (and nothing changed) when the sum does not fit. `const` because the
    // invariants below call it through `sumOf` (contracts pull `const` down the call tree, C13).
    pub const add(&mut this, m Money) bool
        ensures result implies this.get(m.currency) == old(this.get(m.currency)) + m.cents
        ensures !result implies *this == old(this.clone())
    {
        sum := (this.get(m.currency) +? m.cents).None{ return false }
        if sum == 0 {
            this.byCurrency.remove(&m.currency)
        } else {
            this.byCurrency.insert(m.currency, sum)
        }
        true
    }
}

// `const` impl: the `Ledger` invariant combines totals (10.1).
Totals::impl const Combine {
    unit() This => This.empty()

    combine(&this, other &This) ?This {
        mut out := this.clone()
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
)

// A balanced set of lines. Private fields: `make` is the only way in from outside the package.
pub struct Entry(
    lines [dyn]Line,
    pub memo str,
)
    invariant lines.len() >= 2
    invariant sumOf(&lines).Some{it.isZero()}.else{false}

Entry::{
    pub make(lines [dyn]Line, memo str) Res<Entry, EntryFault> {
        if lines.len() < 2 { return Err(.TooFewLines) }
        totals := sumOf(&lines).None{ return Err(.Overflow) }
        if !totals.isZero() { return Err(.Unbalanced) }
        Ok(Entry(lines:, memo:))
    }

    pub const lines(&this) [&]Line => &this.lines
}

const sumOf(lines [&]Line) ?Totals {
    mut sum := Totals.empty()
    for line in lines {
        if !sum.add(line.amount) { return None }
    }
    Some(sum)
}

pub enum PostFault(
    UnknownAccount(id AccountId),
    Overflow(account AccountId),
)

pub struct Ledger(
    names Map<AccountId, str>,
    balances Map<AccountId, Totals>,
    entries [dyn]Entry,
)
    invariant balances.keys().all(Fn{id => names.containsKey(id)})
    invariant grandTotal(&balances).Some{it.isZero()}.else{false}
    invariant.test balances == replay(&names, &entries)
    // The first two are O(accounts) and run in debug builds. The replay is O(entries): checked at the end
    // of every `post` it would make n posts O(n²), so it runs only under `sol test` (C14).

Ledger::{
    pub make() This => This(names: Map.(), balances: Map.(), entries: [dyn]Entry.())

    pub open(&mut this, id AccountId, name str)
        requires !this.names.containsKey(&id)
        ensures this.balance(id) == Some(Totals.empty())
    {
        this.names.insert(id, name)
        this.balances.insert(id, Totals.empty())
    }

    pub const balance(&this, id AccountId) ?Totals => this.balances.get(&id).Some{it.clone()}

    pub const entryCount(&this) uint => this.entries.len()

    pub entries(&this) [&]Entry => &this.entries

    pub balances(&this) &Map<AccountId, Totals> => &this.balances     // `&` only: a `&mut` would be `InvariantLeak`

    // Posts an entry, all or nothing.
    pub post(&mut this, entry Entry) Res<none, PostFault>
        ensures result is Ok(_) implies this.entryCount() == old(this.entryCount()) + 1
        ensures result is Err(_) implies this.balances == old(this.balances.clone())
    {
        for line in entry.lines() {
            if !this.names.containsKey(&line.account) { return Err(.UnknownAccount(id: line.account)) }
        }
        mut next := this.balances.clone()                   // work on a copy: a fault halfway changes nothing
        for line in entry.lines() {
            totals := next.getMut(&line.account).None{ unreachable("every account was checked above") }     // `careful`: a message
            if !totals.add(line.amount) { return Err(.Overflow(account: line.account)) }
        }
        this.balances = next
        this.entries.push(entry)
        Ok
    }
}

// The balances the entries add up to, starting from an empty `Totals` for every open account.
const replay(names &Map<AccountId, str>, entries [&]Entry) Map<AccountId, Totals> {
    mut balances := Map.()
    for id in names.keys() { balances.insert(*id, Totals.empty()) }
    for entry in entries {
        for line in entry.lines() {
            balances.getMut(&line.account).None{ unreachable("an entry names only open accounts") }.add(line.amount)
        }
    }
    balances
}

const grandTotal(balances &Map<AccountId, Totals>) ?Totals {
    mut sum := Totals.empty()
    for totals in balances.values() {
        sum = sum.combine(totals)?
    }
    Some(sum)
}
