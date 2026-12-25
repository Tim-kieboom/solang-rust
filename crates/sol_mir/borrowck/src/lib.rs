//! Ownership on the MIR of a crate, before monomorphization. So far moves: what was moved is not used again,
//! and nothing is moved out of what is behind a reference (GRAMMAR 5.6).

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
