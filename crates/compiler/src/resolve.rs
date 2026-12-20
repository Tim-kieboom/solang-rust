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
