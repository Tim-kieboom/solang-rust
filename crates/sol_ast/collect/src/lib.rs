//! The first stage after the parser: it records every definition of a crate in a [`DefMap`].
//!
//! Collect only records. It gives each item and each member (method, field, variant) a [`DefId`] and a
//! [`DefPath`], puts the items of a package in the type or the value namespace, keeps the imports for
//! later stages (impl blocks are not recorded yet: `Point::impl Trait { .. }` defines nothing), and reports the faults that need nothing but the names: a name defined
//! twice in one package ([`CollectFaultKind::DuplicateItem`]) and an item or import binding named like a child
//! package ([`CollectFaultKind::PackageItemClash`]). Resolving names and imports is the next stage.
//!
//! A [`DefMap`] belongs to one crate. The prelude is a crate of its own and is collected first, so the ids of
//! the user's crate do not change when the prelude does.

mod builder;
mod definition;
mod fault;
mod map;
mod path;
#[cfg(test)]
mod tests;
pub mod visualize;
mod walk;

pub use builder::DefMapBuilder;
pub use definition::{DefId, DefKind, Definition, ItemKind, MemberKind, Namespace, NewDefinition};
pub use fault::{ClashingDeclaration, CollectFault, CollectFaultKind, CollectFaultTag};
pub use map::{
    AliasTarget, DefMap, ImplTarget, ImportRecord, Package, PackageIndex, UnattachedMember, Viewer,
};
pub use path::{DefPath, DefPathSegment, SegmentKind};
pub use walk::{Layer, SourceUnit, collect_crate};
