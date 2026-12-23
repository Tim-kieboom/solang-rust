//! What every import of a crate resolved to: the data behind [`Resolver::check_imports`](crate::Resolver::check_imports)
//! and behind the text form of the resolve stage.

use crate::{Res, ResolveFault, Slot};

/// The place of an import in [`DefMap::imports`](collect::DefMap::imports).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportIndex(pub(crate) usize);

impl ImportIndex {
    /// The import this index names in `map`, the map it was made for.
    pub fn record(self, map: &collect::DefMap) -> &collect::ImportRecord {
        &map.imports()[self.0]
    }
}

/// What one import of a crate resolved to.
#[derive(Debug, Clone)]
pub struct ImportResolution {
    pub record: ImportIndex,
    pub resolved: ResolvedImport,
}

#[derive(Debug, Clone)]
pub enum ResolvedImport {
    /// `import a.b.*`: the package it brings the names of in.
    Glob(Result<Res, ResolveFault>),
    /// `import a.b` and `import a.b.{c, d as e}`: every name it binds.
    Bindings(Vec<BindingResolution>),
}

/// One name an import binds, looked up in each [`Slot`].
#[derive(Debug, Clone)]
pub struct BindingResolution {
    /// The name as it is used in the file: the alias if there is one.
    pub name: Box<str>,
    pub slots: Vec<SlotResolution>,
}

#[derive(Debug, Clone)]
pub struct SlotResolution {
    pub slot: Slot,
    /// What the name means in the slot: `Ok(None)` when it is there, but in another slot only.
    pub outcome: Result<Option<Res>, ResolveFault>,
}

impl ImportResolution {
    /// The faults of the import: the glob's, or the first one of every name that is broken (a broken name is a
    /// fault in each slot, once is enough).
    pub fn faults(&self) -> Vec<&ResolveFault> {
        match &self.resolved {
            ResolvedImport::Glob(package) => package.as_ref().err().into_iter().collect(),
            ResolvedImport::Bindings(bindings) => bindings
                .iter()
                .filter_map(|binding| {
                    binding
                        .slots
                        .iter()
                        .find_map(|slot| slot.outcome.as_ref().err())
                })
                .collect(),
        }
    }

    /// The faults of the import: the glob's, or the first one of every name that is broken (a broken name is a
    /// fault in each slot, once is enough).
    pub fn into_faults(self) -> Vec<ResolveFault> {
        match self.resolved {
            ResolvedImport::Glob(package) => package.err().into_iter().collect(),
            ResolvedImport::Bindings(bindings) => bindings
                .into_iter()
                .filter_map(|binding| {
                    binding
                        .slots
                        .into_iter()
                        .find_map(|slot| slot.outcome.err())
                })
                .collect(),
        }
    }
}
