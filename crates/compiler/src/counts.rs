//! What the stages did, counted: numbers that come out the same on every machine, unlike times, so that a test
//! can hold them to a limit (benchmark plan, step 1).

use std::cell::Cell;
use std::collections::BTreeMap;

/// What the stages did so far, over every crate that was compiled, `std` included.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    /// by crate name: how many times its MIR was built, each time on a THIR typed again: once, and once more for
    /// each round of templates that added instances of it (slice 4)
    pub built: BTreeMap<Box<str>, u32>,
    /// the rounds of templates: how many times the program was found to miss instances, which were then typed
    pub rounds: u32,
    /// the instances that monomorphization made, over every time it ran, constants too
    pub instances: u64,
    /// the types whose drop monomorphization worked out, and the impls it looked at for a `drop` of them, over
    /// every time it ran, constants too
    pub drop_lookups: u64,
    /// the impls that trait queries of typeck looked at, each time one looked
    pub impls_visited: u64,
    /// the statements and terminators that the borrow check's dataflow looked at, each time it looked
    pub borrowck_visits: u64,
    /// the locals and paths that the move analysis carried into the blocks it walked, each time it walked one, over the
    /// check and the elaboration of drops
    pub moves_carried: u64,
    /// the blocks that the move analysis walked, each time it walked one, over the check and the elaboration of
    /// drops
    pub moves_walked: u64,
    /// the blocks that runs of `main` ran
    pub steps: u64,
}

impl Counts {
    /// How many times the MIR of the crate called `name` was built; 0 for one that was not compiled.
    pub fn built_of(&self, name: &str) -> u32 {
        self.built.get(name).copied().unwrap_or_default()
    }
}

/// Where the [`Compiler`](crate::Compiler) counts; some counts are made where it is only read.
#[derive(Debug, Default)]
pub(crate) struct Counter {
    counts: Counts,
    instances: Cell<u64>,
    drop_lookups: Cell<u64>,
    steps: Cell<u64>,
}

impl Counter {
    pub(crate) fn counts(&self) -> Counts {
        Counts {
            instances: self.counts.instances + self.instances.get(),
            drop_lookups: self.counts.drop_lookups + self.drop_lookups.get(),
            steps: self.counts.steps + self.steps.get(),
            ..self.counts.clone()
        }
    }

    pub(crate) fn built(&mut self, name: &str) {
        *self.counts.built.entry(name.into()).or_default() += 1;
    }

    pub(crate) fn round(&mut self) {
        self.counts.rounds += 1;
    }

    pub(crate) fn instances(&self, made: usize) {
        self.instances.set(self.instances.get() + made as u64);
    }

    pub(crate) fn drop_lookups(&self, lookups: u64) {
        self.drop_lookups.set(self.drop_lookups.get() + lookups);
    }

    pub(crate) fn impls_visited(&mut self, visited: u64) {
        self.counts.impls_visited += visited;
    }

    pub(crate) fn borrowck_visits(&mut self, visits: u64) {
        self.counts.borrowck_visits += visits;
    }

    pub(crate) fn moves(&mut self, counts: borrowck::MoveCounts) {
        self.counts.moves_carried += counts.carried;
        self.counts.moves_walked += counts.walked;
    }

    pub(crate) fn steps(&self, steps: u64) {
        self.steps.set(self.steps.get() + steps);
    }
}
