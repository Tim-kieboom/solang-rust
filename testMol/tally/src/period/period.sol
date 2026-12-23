#![strict(standard)]
// Days and sets of days.
//
// Both types have an `invariant` (GRAMMAR 10.4). After the invariant clauses the trailing `::` may
// start the next line (C14), so `Period` keeps its `::impl AutoCopy{}`; the methods are in their own blocks.
//
// `Period` has `pub` fields, but a literal `Period(start:, end:)` is allowed only in this package
// (`InvariantLiteral`, C11): other code goes through `Period.make`.

import crate.combine.Combine

// Days since 2000-01-01.
pub type Day := i32

// The days `start` up to, not including, `end`.
pub struct Period(
    pub start Day,
    pub end Day,
)
    invariant start < end
::impl AutoCopy{}

Period::{
    pub make(start Day, end Day) ?Period {
        if start >= end { return None }
        Some(Period(start:, end:))
    }

    pub const days(&this) i32
        ensures result > 0
    {
        this.end - this.start                               // a contract forces a block body (ContractNeedsBlock)
    }

    pub const contains(&this, d Day) bool => this.start <= d && d < this.end

    // Overlapping or adjacent: the two can be merged into one period.
    pub const touches(&this, other &Period) bool => this.start <= other.end && other.start <= this.end

    pub const covers(&this, other &Period) bool => this.start <= other.start && other.end <= this.end
}

// The order a `PeriodSet` keeps: by start. `const`, so contracts may compare periods (10.1).
Period::impl const Ord {
    cmp(&this, other &This) Ordering => (this.start, this.end).cmp(&(other.start, other.end))
}

// A set of days, kept as periods sorted by start that neither overlap nor touch.
// The fields have no modifier: only this package can build one, so the invariant cannot be skipped.
pub struct PeriodSet(
    periods [dyn]Period,
)
    invariant periods.windows(2).all(Fn{w => w[0].end < w[1].start})

PeriodSet::{
    pub empty() This => This(periods: [dyn]Period.())

    // A `&` into the periods is fine; a `&mut` would be `InvariantLeak`:
    //   pub periodsMut(&mut this) &mut [dyn]Period => &mut this.periods
    pub periods(&this) [&]Period => &this.periods

    pub const contains(&this, d Day) bool
        ensures result == this.periods.iter().any(Fn{p => p.contains(d)})
    {
        i := this.periods.partitionPoint(Fn{p => p.start <= d})        // binary search, so the ensures is the slow twin
        i > 0 && this.periods[i - 1].contains(d)
    }

    pub const covers(&this, p &Period) bool => this.periods.iter().any(Fn{q => q.covers(p)})

    pub const isSubsetOf(&this, other &PeriodSet) bool => this.periods.iter().all(Fn{p => other.covers(p)})

    pub const dayCount(&this) i64 => this.periods.iter().map(Fn{p => i64.(p.days())}).sum()

    // Adds the days of `p`, merging it with every period it touches.
    pub insert(&mut this, p Period)
        ensures this.covers(&p)
        ensures old(this.clone()).isSubsetOf(this)
        ensures this.dayCount() <= old(this.dayCount()) + i64.(p.days())
    {
        mut merged := p
        mut kept := [dyn]Period.()
        for q in this.periods.drain(..) {
            if q.touches(&merged) {
                merged = Period(start: merged.start.min(q.start), end: merged.end.max(q.end))
            } else {
                kept.push(q)
            }
        }
        at := kept.partitionPoint(Fn{q => q.start < merged.start})
        kept.insert(at, merged)
        this.periods = kept
    }
}

PeriodSet::impl Combine {
    unit() This => This.empty()

    combine(&this, other &This) ?This {
        mut out := this.clone()
        for p in &other.periods { out.insert(*p) }
        Some(out)                                           // a union always fits
    }
}
