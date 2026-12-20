//! The stage after collect: it gives names a meaning.
//!
//! This first part walks a full path (`crate.shapes.area`, `crate.this.net.connect`, `extern.std.prelude.max`,
//! GRAMMAR 5.43) over the [`DefMap`](collect::DefMap)s of the crates: the packages first, then one item, then
//! the members of a type. What it cannot decide from names alone stays behind as the **tail** of the path, for
//! typeck. Imports, locals and the HIR come in later parts.

mod crates;
mod fault;
mod path;
mod res;
#[cfg(test)]
mod tests;

pub use crates::{AddCrateError, Crates};
pub use fault::{ResolveFault, ResolveFaultKind};
pub use path::{PathRoot, PathSegment, RawPath, ResolvedPath, Resolver};
pub use res::Res;
