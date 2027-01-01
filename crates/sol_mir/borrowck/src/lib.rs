//! Ownership on the MIR of a crate, before monomorphization: what was moved is not used again, and nothing is
//! moved out of what is behind a reference or has `Drop` (GRAMMAR 5.6, 5.16); then which drops run; and then
//! that what is borrowed is left alone while the reference is in use.

mod borrows;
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
        let (faults, carried) = moves::check(body, type_name);
        checked.faults.extend(faults);
        checked.carried += carried;
    }
    checked
}

/// What [`check_crate`] found, and how much it carried.
#[derive(Debug, Default)]
pub struct Moves {
    pub faults: Vec<MoveFault>,
    /// the locals and paths that the move analysis carried into the blocks it walked, each time it walked one: a count
    /// that does not depend on the machine, for the benchmarks
    pub carried: u64,
}

/// The borrow faults of every body of `mir`, whose drops are elaborated: one that no longer runs uses
/// nothing. `thir` is that of the same crate, and `signature_of` gives that of a function of any crate.
pub fn check_borrows<'a>(
    mir: &'a mir::Mir,
    thir: &'a thir::Thir,
    signature_of: &'a dyn Fn(DefId) -> Option<&'a thir::Signature>,
) -> Borrows {
    let mut checked = Borrows::default();
    let bodies = mir
        .bodies()
        .map(|(def, body)| (Some(def), body))
        .chain(mir.default_values().map(|body| (None, body)));
    for (def, body) in bodies {
        let (faults, visits) = borrows::check(body, thir, mir.types(), signature_of, def);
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

/// Makes each drop of `mir` leave alone what was moved away, with a flag where that depends on the way there.
/// Gives the paths that its move analysis carried, as [`Moves::carried`] counts them.
pub fn elaborate_drops(mir: &mut mir::Mir) -> u64 {
    let bool = mir.intern(thir::Type::Primitive(vocab::InternalType::Bool));
    mir.all_bodies_mut()
        .map(|body| drops::elaborate(body, bool))
        .sum()
}

/// The last character of `span`, which of a block is its `}`.
fn closing(span: Span) -> Span {
    let start = SpanLine {
        offset: span.end.offset.saturating_sub(1),
        ..span.end
    };
    Span { start, ..span }
}
