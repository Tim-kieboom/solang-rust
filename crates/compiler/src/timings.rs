//! How long each stage of the compiler took, over every crate that was compiled, `std` included.

use std::time::{Duration, Instant};

/// A stage, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Parse,
    Collect,
    Resolve,
    Lower,
    TypeCheck,
    Mir,
    BorrowCheck,
    Layout,
    Constants,
    Monomorphize,
}

impl Stage {
    const ALL: [Self; 10] = [
        Self::Parse,
        Self::Collect,
        Self::Resolve,
        Self::Lower,
        Self::TypeCheck,
        Self::Mir,
        Self::BorrowCheck,
        Self::Layout,
        Self::Constants,
        Self::Monomorphize,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Parse => "parse",
            Self::Collect => "collect",
            Self::Resolve => "resolve",
            Self::Lower => "lower to HIR",
            Self::TypeCheck => "type check",
            Self::Mir => "build MIR",
            Self::BorrowCheck => "borrow check",
            Self::Layout => "layout",
            Self::Constants => "constants",
            Self::Monomorphize => "monomorphize",
        }
    }
}

/// The time of each [`Stage`] so far.
#[derive(Debug, Clone, Copy, Default)]
pub struct Timings([Duration; Stage::ALL.len()]);

impl Timings {
    /// Every stage with its time, in the order they run.
    pub fn stages(&self) -> impl Iterator<Item = (Stage, Duration)> {
        Stage::ALL.into_iter().zip(self.0)
    }

    pub fn total(&self) -> Duration {
        self.0.iter().sum()
    }

    /// Counts the time since `clock` for `stage`, and starts the clock again.
    pub(crate) fn lap(&mut self, stage: Stage, clock: &mut Instant) {
        let now = Instant::now();
        self.0[stage as usize] += now - *clock;
        *clock = now;
    }

    /// [`Timings::lap`] for a stage that runs others: what those counted since `before`, a total, is theirs.
    pub(crate) fn lap_around(&mut self, stage: Stage, clock: &mut Instant, before: Duration) {
        let inner = self.total() - before;
        let now = Instant::now();
        self.0[stage as usize] += (now - *clock).saturating_sub(inner);
        *clock = now;
    }
}
