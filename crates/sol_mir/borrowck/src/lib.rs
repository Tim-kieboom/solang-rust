//! Ownership on the MIR of a crate, before monomorphization: what was moved is not used again, and nothing is
//! moved out of what is behind a reference or has `Drop` (GRAMMAR 5.6, 5.16); then which drops run; and then
//! that what is borrowed is left alone while the reference is in use.

mod borrows;
mod captures;
mod drops;
mod fault;
mod moves;

use collect::DefId;
use thir::TypeId;
use utils::span::{Span, SpanLine};

pub use fault::{MoveFault, MoveFaultKind, MoveFaultTag};

/// The faults of every body of `mir`; `type_name` is a type of it in sol syntax.
pub fn check_crate(mir: &mir::Mir, type_name: &dyn Fn(TypeId) -> String) -> Moves {
    let mut checked = Moves::default();
    let bodies = mir
        .bodies()
        .map(|(_, body)| body)
        .chain(mir.default_values());
    for body in bodies {
        let (faults, counts, decided) = moves::check(body, type_name);
        checked.faults.extend(faults);
        checked.counts.add(counts);
        checked.drops.0.push(decided);
    }
    checked
}

/// What [`check_crate`] found, and how much its move analysis did.
#[derive(Debug, Default)]
pub struct Moves {
    pub faults: Vec<MoveFault>,
    pub counts: MoveCounts,
    /// what becomes of the drops of each body, for [`elaborate_checked`]
    pub drops: Drops,
}

/// What becomes of the drops of each body of a crate, in the order of [`mir::Mir::all_bodies_mut`].
#[derive(Default)]
pub struct Drops(Vec<drops::Decisions>);

impl std::fmt::Debug for Drops {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Drops({} bodies)", self.0.len())
    }
}

/// How much the move analysis did: counts that do not depend on the machine, for the benchmarks.
#[derive(Debug, Default, Clone, Copy)]
pub struct MoveCounts {
    /// the locals and paths that it carried into the blocks it walked, each time it walked one
    pub carried: u64,
    /// the blocks it walked, each time it walked one
    pub walked: u64,
}

impl MoveCounts {
    pub fn add(&mut self, other: Self) {
        self.carried += other.carried;
        self.walked += other.walked;
    }
}

/// The signature of a function of any crate.
pub(crate) type SignatureOf<'a> = &'a dyn Fn(DefId) -> Option<&'a thir::Signature>;

/// The borrow faults of every body of `mir`, whose drops are elaborated: one that no longer runs uses
/// nothing. `thir` is that of the same crate, and `signature_of` gives that of a function of any crate.
pub fn check_borrows<'a>(
    mir: &'a mir::Mir,
    thir: &'a thir::Thir,
    signature_of: &'a dyn Fn(DefId) -> Option<&'a thir::Signature>,
) -> Borrows {
    let mut checked = Borrows::default();
    let captures = captures::Captures {
        thir,
        mir,
        signature_of,
    };
    let bodies = mir
        .bodies()
        .map(|(def, body)| (Some(def), body))
        .chain(mir.default_values().map(|body| (None, body)));
    for (def, body) in bodies {
        let (faults, visits) = borrows::check(body, mir.types(), captures, def);
        checked.faults.extend(faults);
        checked.visits += visits;
    }
    checked
}

/// What [`check_borrows`] found, and how much it looked at.
#[derive(Debug, Default)]
pub struct Borrows {
    pub faults: Vec<MoveFault>,
    /// the statements and terminators that its dataflow looked at, each time it looked: a count that does not
    /// depend on the machine, for the benchmarks
    pub visits: u64,
}

/// Elaborates the drops of `mir` as [`check_crate`] decided them, from the walk it made already; `drops` are
/// those of this `mir`, before anything changed it.
pub fn elaborate_checked(mir: &mut mir::Mir, drops: Drops) {
    let bool = mir.intern(thir::Type::Primitive(vocab::InternalType::Bool));
    for (body, decided) in mir.all_bodies_mut().zip(drops.0) {
        drops::apply(body, decided, bool);
    }
}

/// Makes each drop of `mir` leave alone what was moved away, with a flag where that depends on the way there.
/// Gives how much its move analysis did.
pub fn elaborate_drops(mir: &mut mir::Mir) -> MoveCounts {
    let bool = mir.intern(thir::Type::Primitive(vocab::InternalType::Bool));
    let mut counts = MoveCounts::default();
    for body in mir.all_bodies_mut() {
        counts.add(drops::elaborate(body, bool));
    }
    counts
}

/// The last character of `span`, which of a block is its `}`.
fn closing(span: Span) -> Span {
    let start = SpanLine {
        offset: span.end.offset.saturating_sub(1),
        ..span.end
    };
    Span { start, ..span }
}
