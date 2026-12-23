//! What a name means in a file: its package's own items, then its imports, then the prelude.
//!
//! Imports are resolved lazily, one name at a time. A name that an explicit import binds is looked up through
//! the package it names; what that package offers is its own items and the names its `pub import`s re-export
//! (GRAMMAR 2.1). A re-exported name has the visibility of the import, not of the item. A lookup that comes back to
//! itself through explicit imports is an [`ImportCycle`](ResolveFaultKind::ImportCycle); through globs it just adds
//! nothing, so mutual glob re-exports are fine.

use ast::{CrateId, Import, ImportRoot, ImportTarget, Visibility};
use collect::{DefMap, ImportRecord, Namespace, PackageIndex, Viewer};
use tokenizer::token::Ident;
use utils::{collections::shared_str::SharedStr, fault::Faultable, span::Span};

use crate::{
    BindingResolution, Crates, ImportResolution, Res, ResolveFault, ResolveFaultKind,
    ResolvedImport, SlotResolution,
};

/// Where a name can live: types and values are the two namespaces of a package, and an import can also bind a
/// package (`import crate.work.queue`, then `queue.push(x)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    Type,
    Value,
    Package,
}

impl Slot {
    pub(crate) const ALL: [Slot; 3] = [Slot::Type, Slot::Value, Slot::Package];

    fn namespace(self) -> Option<Namespace> {
        match self {
            Self::Type => Some(Namespace::Type),
            Self::Value => Some(Namespace::Value),
            Self::Package => None,
        }
    }
}

impl From<Namespace> for Slot {
    fn from(namespace: Namespace) -> Self {
        match namespace {
            Namespace::Type => Self::Type,
            Namespace::Value => Self::Value,
        }
    }
}

/// What a package offers under one name to one viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Found {
    Res(Res),
    /// There is such a name, but this viewer may not use it.
    Hidden,
    Missing,
}

/// How a lookup reached a package: through a name written in an import, or through a glob.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Explicit,
    Glob,
}

type Key = (CrateId, PackageIndex, Slot, SharedStr);

/// One name an explicit import puts in scope.
struct ExplicitBinding<'import> {
    /// The name as it is used: the alias if there is one.
    bound: &'import Ident,
    /// The packages to walk after the root.
    prefix: &'import [Ident],
    /// The name looked up in the last package: an item or a child package.
    item: &'import Ident,
}

fn explicit_bindings(import: &Import) -> Vec<ExplicitBinding<'_>> {
    match &import.target {
        ImportTarget::Glob => vec![],
        ImportTarget::Package { name } => {
            let Some((item, prefix)) = import.segments.split_last() else {
                return vec![];
            };
            vec![ExplicitBinding {
                bound: import.alias.as_ref().unwrap_or(name),
                prefix,
                item,
            }]
        }
        ImportTarget::Items { items, .. } => items
            .iter()
            .map(|item| ExplicitBinding {
                bound: item.alias.as_ref().unwrap_or(&item.name),
                prefix: &import.segments,
                item: &item.name,
            })
            .collect(),
    }
}

fn fault(kind: ResolveFaultKind, span: Span) -> ResolveFault {
    ResolveFault::new_error(kind, span)
}

fn boxed(name: &str) -> Box<str> {
    name.to_string().into_boxed_str()
}

fn viewer_of(record: &ImportRecord, krate: CrateId) -> Viewer {
    Viewer {
        krate,
        package: record.package,
        file: record.file,
    }
}

/// Can `viewer` use what a `pub import` of this visibility in `package` of `krate` re-exports?
fn reexport_visible(
    visibility: Visibility,
    krate: CrateId,
    package: PackageIndex,
    viewer: &Viewer,
) -> bool {
    match visibility {
        Visibility::Private => false,
        Visibility::PubThis => viewer.krate == krate && viewer.package == package,
        Visibility::PubCrate => viewer.krate == krate,
        Visibility::Pub => true,
    }
}

pub(crate) struct Lookup<'crates> {
    crates: &'crates Crates,
    /// The (package, slot, name) lookups in progress, to notice one that comes back to itself.
    stack: Vec<Key>,
}

impl<'crates> Lookup<'crates> {
    pub(crate) fn new(crates: &'crates Crates) -> Self {
        Self {
            crates,
            stack: vec![],
        }
    }

    /// The meaning of `name` in `slot` as written in the file of `from`: an item of its package, an explicit
    /// import, a glob import, then the prelude. `span` is where the name is used.
    pub(crate) fn scope(
        &mut self,
        from: &Viewer,
        slot: Slot,
        name: &str,
        span: Span,
    ) -> Result<Option<Res>, ResolveFault> {
        let crates = self.crates;
        let Some(map) = crates.get(from.krate) else {
            return Ok(None);
        };

        if let Some(namespace) = slot.namespace()
            && let Some(id) = map.lookup(from.package, namespace, name, from).first()
        {
            return Ok(Some(Res::Definition(*id)));
        }

        let records = || {
            map.imports()
                .iter()
                .filter(|record| record.file == from.file && record.package == from.package)
        };

        for record in records() {
            for binding in explicit_bindings(&record.import) {
                if &*binding.bound.str == name
                    && let Some(res) = self.bind(from, record, &binding, slot)?
                {
                    return Ok(Some(res));
                }
            }
        }

        let mut through_globs: Vec<Res> = vec![];
        for record in records() {
            if !matches!(record.import.target, ImportTarget::Glob) {
                continue;
            }
            let (target_map, target) = self.glob_target(from, record)?;
            let found = self.exported(target_map, target, slot, name, from, Edge::Glob, span)?;
            if let Found::Res(res) = found
                && !through_globs.contains(&res)
            {
                through_globs.push(res);
            }
        }
        match through_globs.as_slice() {
            [] => {}
            [only] => return Ok(Some(*only)),
            _ => {
                return Err(fault(
                    ResolveFaultKind::AmbiguousName { name: boxed(name) },
                    span,
                ));
            }
        }

        self.prelude(from, slot, name, span)
    }

    /// The package `std.prelude`, if there is a `std` crate with one.
    fn prelude(
        &mut self,
        from: &Viewer,
        slot: Slot,
        name: &str,
        span: Span,
    ) -> Result<Option<Res>, ResolveFault> {
        let Some(std) = self.crates.by_name("std") else {
            return Ok(None);
        };
        let Some(prelude) = std
            .root_package()
            .and_then(|root| std.child_package(root, "prelude"))
        else {
            return Ok(None);
        };

        match self.exported(std, prelude, slot, name, from, Edge::Glob, span)? {
            Found::Res(res) => Ok(Some(res)),
            Found::Hidden | Found::Missing => Ok(None),
        }
    }

    /// What `package` offers under `name` to `viewer`: its own items the viewer can see, then the names its
    /// `pub import`s re-export. A re-export is seen with the visibility of the import.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exported(
        &mut self,
        map: &'crates DefMap,
        package: PackageIndex,
        slot: Slot,
        name: &str,
        viewer: &Viewer,
        edge: Edge,
        span: Span,
    ) -> Result<Found, ResolveFault> {
        let key = (map.krate(), package, slot, SharedStr::new(name));
        if self.stack.contains(&key) {
            return match edge {
                Edge::Explicit => Err(fault(
                    ResolveFaultKind::ImportCycle { name: boxed(name) },
                    span,
                )),
                Edge::Glob => Ok(Found::Missing),
            };
        }

        self.stack.push(key);
        let result = self.exported_unguarded(map, package, slot, name, viewer, span);
        self.stack.pop();
        result
    }

    fn exported_unguarded(
        &mut self,
        map: &'crates DefMap,
        package: PackageIndex,
        slot: Slot,
        name: &str,
        viewer: &Viewer,
        span: Span,
    ) -> Result<Found, ResolveFault> {
        let mut hidden = false;

        if let Some(namespace) = slot.namespace() {
            let named = map.named(package, namespace, name);
            if let Some(id) = map.lookup(package, namespace, name, viewer).first() {
                return Ok(Found::Res(Res::Definition(*id)));
            }
            hidden |= !named.is_empty();
        }

        let records = || {
            map.imports().iter().filter(|record| {
                record.package == package && record.import.visibility != Visibility::Private
            })
        };

        // an explicit re-export beats a glob re-export, wherever each is written
        for record in records() {
            let visible = reexport_visible(record.import.visibility, map.krate(), package, viewer);
            let importer = viewer_of(record, map.krate());

            for binding in explicit_bindings(&record.import) {
                if &*binding.bound.str != name {
                    continue;
                }
                if let Some(res) = self.bind(&importer, record, &binding, slot)? {
                    if visible {
                        return Ok(Found::Res(res));
                    }
                    hidden = true;
                }
            }
        }

        // then the globs: two different items of one name are ambiguous, as in `scope`
        let mut through_globs: Vec<Res> = vec![];
        for record in records() {
            let visible = reexport_visible(record.import.visibility, map.krate(), package, viewer);
            if !matches!(record.import.target, ImportTarget::Glob) || !visible {
                continue;
            }
            let importer = viewer_of(record, map.krate());
            let (target_map, target) = self.glob_target(&importer, record)?;
            match self.exported(target_map, target, slot, name, &importer, Edge::Glob, span)? {
                Found::Res(res) if !through_globs.contains(&res) => through_globs.push(res),
                Found::Res(_) | Found::Missing => {}
                Found::Hidden => hidden = true,
            }
        }
        match through_globs.as_slice() {
            [] => {}
            [only] => return Ok(Found::Res(*only)),
            _ => {
                return Err(fault(
                    ResolveFaultKind::AmbiguousName { name: boxed(name) },
                    span,
                ));
            }
        }

        Ok(if hidden {
            Found::Hidden
        } else {
            Found::Missing
        })
    }

    /// What one name of an explicit import means in `slot`, as seen from the importing file `from`.
    /// `None` when the name is there, but not in this slot. A name that is in no slot at all is an unknown item,
    /// one that exists but may not be used from this file is private.
    fn bind(
        &mut self,
        from: &Viewer,
        record: &ImportRecord,
        binding: &ExplicitBinding<'_>,
        slot: Slot,
    ) -> Result<Option<Res>, ResolveFault> {
        let (map, package) = self.walk_packages(from, record, binding.prefix)?;
        let span = record.import.span;

        let look = |lookup: &mut Self, slot: Slot| -> Result<Found, ResolveFault> {
            let Some(package) = package else {
                return Ok(Found::Missing);
            };
            if slot == Slot::Package
                && let Some(child) = map.child_package(package, &binding.item.str)
            {
                return Ok(Found::Res(Res::Package {
                    krate: map.krate(),
                    package: child,
                }));
            }
            lookup.exported(
                map,
                package,
                slot,
                &binding.item.str,
                from,
                Edge::Explicit,
                span,
            )
        };

        match look(self, slot)? {
            Found::Res(res) => return Ok(Some(res)),
            Found::Hidden => {
                let name = boxed(&binding.item.str);
                return Err(fault(
                    ResolveFaultKind::PrivateItem { name },
                    binding.item.span,
                ));
            }
            Found::Missing => {}
        }

        for other in Slot::ALL.into_iter().filter(|other| *other != slot) {
            if look(self, other)? != Found::Missing {
                return Ok(None);
            }
        }
        let name = boxed(&binding.item.str);
        Err(fault(
            ResolveFaultKind::UnknownItem { name },
            binding.item.span,
        ))
    }

    /// The crate and package an import path starts in, then the packages of `prefix`.
    fn walk_packages(
        &self,
        from: &Viewer,
        record: &ImportRecord,
        prefix: &[Ident],
    ) -> Result<(&'crates DefMap, Option<PackageIndex>), ResolveFault> {
        let current = self.crates.get(from.krate).ok_or_else(|| {
            fault(
                ResolveFaultKind::UnknownCrate {
                    name: "this crate".into(),
                },
                record.import.span,
            )
        })?;

        let (map, mut package) = match &record.import.root {
            ImportRoot::Crate => (current, current.root_package()),
            ImportRoot::Local { .. } => (current, Some(record.package)),
            ImportRoot::External(name) => {
                let Some(map) = self.crates.by_name(&name.str) else {
                    let kind = ResolveFaultKind::UnknownCrate {
                        name: boxed(&name.str),
                    };
                    return Err(fault(kind, name.span));
                };
                (map, map.root_package())
            }
        };

        for segment in prefix {
            let child = package.and_then(|package| map.child_package(package, &segment.str));
            let Some(child) = child else {
                let kind = ResolveFaultKind::UnknownPackage {
                    name: boxed(&segment.str),
                };
                return Err(fault(kind, segment.span));
            };
            package = Some(child);
        }
        Ok((map, package))
    }

    /// The package a glob import names.
    pub(crate) fn glob_target(
        &self,
        from: &Viewer,
        record: &ImportRecord,
    ) -> Result<(&'crates DefMap, PackageIndex), ResolveFault> {
        let (map, package) = self.walk_packages(from, record, &record.import.segments)?;
        let Some(package) = package else {
            let kind = ResolveFaultKind::UnknownPackage {
                name: boxed(map.crate_name()),
            };
            return Err(fault(kind, record.import.span));
        };
        Ok((map, package))
    }

    /// Resolves every explicit binding (in each slot) and glob of the imports of `krate` once.
    pub(crate) fn import_resolutions(&mut self, krate: CrateId) -> Vec<ImportResolution> {
        let crates = self.crates;
        let Some(map) = crates.get(krate) else {
            return vec![];
        };

        let mut resolutions = vec![];
        for (index, record) in map.imports().iter().enumerate() {
            let from = viewer_of(record, krate);

            let resolved = if matches!(record.import.target, ImportTarget::Glob) {
                let package = self.glob_target(&from, record);
                ResolvedImport::Glob(package.map(|(map, package)| Res::Package {
                    krate: map.krate(),
                    package,
                }))
            } else {
                let mut bindings = vec![];
                for binding in explicit_bindings(&record.import) {
                    let slots = Slot::ALL
                        .into_iter()
                        .map(|slot| SlotResolution {
                            slot,
                            outcome: self.bind(&from, record, &binding, slot),
                        })
                        .collect();
                    bindings.push(BindingResolution {
                        name: boxed(&binding.bound.str),
                        slots,
                    });
                }
                ResolvedImport::Bindings(bindings)
            };

            // an import that binds nothing (an empty group) is not worth a line
            if matches!(&resolved, ResolvedImport::Bindings(bindings) if bindings.is_empty()) {
                continue;
            }
            resolutions.push(ImportResolution {
                record: index,
                resolved,
            });
        }
        resolutions
    }

    /// Every fault of the imports of `krate`, so that a broken import is reported even when nothing uses it.
    pub(crate) fn check_imports(&mut self, krate: CrateId) -> Vec<ResolveFault> {
        let mut faults: Vec<ResolveFault> = self
            .import_resolutions(krate)
            .into_iter()
            .flat_map(to_resolve_faults)
            .collect();

        faults.sort_by_key(|fault| {
            (
                fault.span.path,
                fault.span.start.line,
                fault.span.start.offset,
            )
        });
        faults.dedup_by(|later, earlier| {
            later.span == earlier.span && later.kind.to_string() == earlier.kind.to_string()
        });
        faults
    }
}

fn to_resolve_faults(resolution: ImportResolution) -> std::vec::IntoIter<ResolveFault> {
    resolution.into_faults().into_iter()
}
