// Days and sets of days.
//
// `Period` has `pub` fields, so another package can write a backwards literal; `Period.make` is the
// checked way in, and refuses an empty or backwards period.

import crate.combine.Combine

// Days since 2000-01-01.
pub type Day := i32

// The days `start` up to, not including, `end`.
pub struct Period(
    pub start Day,
    pub end Day,
)::impl AutoCopy{}

Period::{
    pub make(start Day, end Day) ?Period {
        if start >= end { return None }
        Some(Period(start:, end:))
    }

    pub days(&this) i32 => this.end - this.start

    pub contains(&this, d Day) bool => this.start <= d && d < this.end

    // Overlapping or adjacent: the two can be merged into one period.
    pub touches(&this, other &Period) bool => this.start <= other.end && other.start <= this.end

    pub covers(&this, other &Period) bool => this.start <= other.start && other.end <= this.end
}

// The order a `PeriodSet` keeps: by start, then by end. That is the order of the fields, so the
// generated impls say it (5.14); they are written, never implicit for a struct.
Period::impl(PartialOrd, Ord) {}

// A set of days, kept as periods sorted by start that neither overlap nor touch.
// The fields have no modifier: only this package can build one.
pub struct PeriodSet(
    sorted [dyn]Period,                                 // not `periods`: that is the method (FieldMethodClash)
)

PeriodSet::{
    pub empty() This => This(sorted: [dyn]Period.())

    pub periods(&this) [&]Period => &this.sorted

    // A binary search; the tests compare it with a linear scan.
    pub contains(&this, d Day) bool {
        i := this.sorted.partitionPoint(Fn{p => p.start <= d})
        i > 0 && this.sorted[i - 1].contains(d)
    }

    pub covers(&this, p &Period) bool => this.sorted.iter().any(Fn{q => q.covers(p)})

    pub isSubsetOf(&this, other &PeriodSet) bool => this.sorted.iter().all(Fn{p => other.covers(p)})

    pub dayCount(&this) i64 => this.sorted.iter().map(Fn{p => i64.(p.days())}).sum()

    // Adds the days of `p`, merging it with every period it touches.
    pub insert(&mut this, p Period) {
        mut merged := p
        mut kept := [dyn]Period.()
        for q in this.sorted.drain(..) {
            if q.touches(&merged) {
                merged = Period(start: merged.start.min(q.start), end: merged.end.max(q.end))
            } else {
                kept.push(q)
            }
        }
        at := kept.partitionPoint(Fn{q => q.start < merged.start})
        kept.insert(at, merged)
        this.sorted = kept
    }
}

PeriodSet::impl Combine {
    unit() This => This.empty()

    combine(&this, other &This) ?This {
        mut out := this.copy
        for p in &other.sorted { out.insert(*p) }
        Some(out)                                           // a union always fits
    }
}
