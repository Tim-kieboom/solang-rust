//! The stage after collect: it gives names a meaning.
//!
//! This first part walks a full path (`crate.shapes.area`, `crate.this.net.connect`, `extern.std.prelude.max`,
//! GRAMMAR 5.43) over the [`DefMap`](collect::DefMap)s of the crates: the packages first, then one item, then
//! the members of a type. What it cannot decide from names alone stays behind as the **tail** of the path, for
//! typeck. Names come from the scope of a file (its own items, its imports, then the prelude); imports are resolved
//! lazily, one name at a time. Locals and the HIR come in later parts.

mod attach;
mod crates;
mod fault;
mod path;
mod res;
mod resolution;
mod scope;
#[cfg(test)]
mod tests;
pub mod visualize;

pub use attach::{Attached, Attachment, Owner};
pub use crates::{AddCrateError, Crates};
pub use fault::{ResolveFault, ResolveFaultKind, ResolveFaultTag};
pub use path::{PathRoot, PathSegment, RawPath, ResolvedPath, Resolver};
pub use res::Res;
pub use resolution::{
    BindingResolution, ImportIndex, ImportResolution, ResolvedImport, SlotResolution,
};
pub use scope::Slot;
