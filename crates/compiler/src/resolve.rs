//! Runs the resolve stage over collected crates.

use ast::CrateId;
use resolve::{Crates, Resolver};

use crate::CompileFault;

/// The faults of the imports of `krate`, every import resolved once whether or not anything uses it. `crates` holds
/// the [`DefMap`](collect::DefMap) of `krate` and of every crate it can reach (`std` first, once there is one).
pub fn check_imports(crates: &Crates, krate: CrateId) -> Vec<CompileFault> {
    Resolver::new(crates)
        .check_imports(krate)
        .into_iter()
        .map(CompileFault::from)
        .collect()
}

/// The faults of the members of `krate` that no type of their own package owns: a receiver that names no type
/// here, and a method on a primitive or a foreign type that the crate may not add.
pub fn attach_members(crates: &Crates, krate: CrateId) -> Vec<CompileFault> {
    Resolver::new(crates)
        .attach_members(krate)
        .faults()
        .iter()
        .cloned()
        .map(CompileFault::from)
        .collect()
}
