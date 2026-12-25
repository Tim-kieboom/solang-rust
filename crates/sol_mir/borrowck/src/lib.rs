//! Ownership on the MIR of a crate, before monomorphization. So far moves: what was moved is not used again,
//! and nothing is moved out of what is behind a reference or has `Drop` (GRAMMAR 5.6, 5.16); and then which
//! drops run.

mod drops;
mod fault;
mod moves;

pub use fault::{MoveFault, MoveFaultKind, MoveFaultTag};

/// The faults of every body of `mir`.
pub fn check_crate(mir: &mir::Mir) -> Vec<MoveFault> {
    mir.bodies()
        .map(|(_, body)| body)
        .chain(mir.default_values())
        .flat_map(moves::check)
        .collect()
}

/// Makes each drop of `mir` leave alone what was moved away, with a flag where that depends on the way there.
pub fn elaborate_drops(mir: &mut mir::Mir) {
    let bool = mir.intern(thir::Type::Primitive(vocab::InternalType::Bool));
    for body in mir.all_bodies_mut() {
        drops::elaborate(body, bool);
    }
}
