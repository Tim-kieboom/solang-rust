//! What a name means in a file: its package's own items, then its imports, then the prelude.
//!
//! Imports are resolved lazily, one name at a time. A name that an explicit import binds is looked up through
//! the package it names; what that package offers is its own items and the names its `pub import`s re-export
//! (GRAMMAR 2.1). A re-exported name has the visibility of the import, not of the item. A lookup that comes back to
//! itself through explicit imports is an [`ImportCycle`](ResolveFaultKind::ImportCycle); through globs it just adds
//! nothing, so mutual glob re-exports are fine.

use faults::Faultable;
use std::collections::HashSet;

use ast::{CrateId, Import, ImportRoot, ImportTarget, Visibility};
use collect::{DefId, DefKind, DefMap, ImportRecord, Namespace, PackageIndex, Viewer};
use utils::{collections::shared_str::SharedStr, span::Span};
use vocab::Ident;

use crate::{
    BindingResolution, Crates, ImportIndex, ImportResolution, Res, ResolveFault, ResolveFaultKind,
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

/// What a lookup asks of a package: `name` in `slot`, for `viewer`, written at `span`.
#[derive(Clone, Copy)]
pub(crate) struct Ask<'a> {
    pub slot: Slot,
    pub name: &'a SharedStr,
    pub viewer: &'a Viewer,
    pub span: Span,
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
        package: record.package(),
        file: record.file(),
    }
}

/// Can `viewer` use what a `pub import` of this visibility in `package` of `krate` re-exports?
fn reexport_visible(
    visibility: Visibility,
    krate: CrateId,
    package: PackageIndex,
    viewer: &Viewer,
) -> bool {
    // a private import re-exports nothing; the rest is the one rule of visibility
    visibility != Visibility::Private && viewer.can_see(visibility, krate, package)
}

/// The `pub import`s of a package: what it offers other packages.
fn reexports(map: &DefMap, package: PackageIndex) -> impl Iterator<Item = &ImportRecord> {
    map.imports_in(package)
        .filter(|record| record.import().visibility != Visibility::Private)
}

pub(crate) struct Lookup<'crates> {
    crates: &'crates Crates,
    /// the imports of the bodies around the code that looks, which count before those of its file
    block_imports: Vec<&'crates ImportRecord>,
    /// The (package, slot, name) lookups in progress, to notice one that comes back to itself.
    stack: Vec<Key>,
    visits: usize,
}

impl<'crates> Lookup<'crates> {
    pub(crate) fn new(crates: &'crates Crates) -> Self {
        Self {
            crates,
            block_imports: vec![],
            stack: vec![],
            visits: 0,
        }
    }

    pub(crate) fn with_block_imports(self, block_imports: Vec<&'crates ImportRecord>) -> Self {
        Self {
            block_imports,
            ..self
        }
    }

    /// The imports that bind names for `from`: those of the bodies it is in, then those of its file.
    fn imports_for(&self, from: &Viewer) -> Vec<&'crates ImportRecord> {
        let Some(map) = self.crates.get(from.krate) else {
            return vec![];
        };
        let in_file =
            |record: &&ImportRecord| record.file() == from.file && record.package() == from.package;
        // the innermost block was entered last, and wins
        let around = self.block_imports.iter().rev().copied().filter(in_file);
        around
            .chain(map.imports_in(from.package).filter(in_file))
            .collect()
    }

    /// How many packages a glob search looked into so far, for the tests.
    #[cfg(test)]
    pub(crate) fn visits(&self) -> usize {
        self.visits
    }

    /// The meaning of `name` in `slot` as written in the file of `from`: an item of its package, an explicit
    /// import, a glob import, then the prelude. `span` is where the name is used.
    pub(crate) fn scope(
        &mut self,
        from: &Viewer,
        slot: Slot,
        name: &SharedStr,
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

        let records = self.imports_for(from);

        for record in &records {
            for binding in explicit_bindings(record.import()) {
                if binding.bound.str == *name
                    && let Some(res) = self.bind(from, record, &binding, slot)?
                {
                    return Ok(Some(res));
                }
            }
        }

        let mut through_globs: Vec<Res> = vec![];
        for record in &records {
            if !matches!(record.import().target, ImportTarget::Glob) {
                continue;
            }
            // a glob that names nothing is reported by `check_imports`; it brings in no names, and no fault here
            let Ok((target_map, target)) = self.glob_target(from, record) else {
                continue;
            };
            let ask = Ask {
                slot,
                name,
                viewer: from,
                span,
            };
            let found = self.exported(target_map, target, ask, Edge::Glob)?;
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

    /// Whether a local called `name` would hide something: a function or constant of the package, an import, or
    /// a type of the prelude (GRAMMAR 4.1). Prelude functions may be hidden. An import that is broken is
    /// reported where imports are checked.
    pub(crate) fn hides_item(&mut self, from: &Viewer, name: &SharedStr, span: Span) -> bool {
        let imported = self.imports_for(from).iter().any(|record| {
            explicit_bindings(record.import())
                .iter()
                .any(|binding| binding.bound.str == *name)
        });
        if imported {
            return true;
        }

        let prelude_value = self.prelude(from, Slot::Value, name, span).ok().flatten();
        if let Ok(Some(res @ Res::Definition(def))) = self.scope(from, Slot::Value, name, span)
            && Some(res) != prelude_value
            && self.is_function_or_constant(def)
        {
            return true;
        }

        matches!(self.prelude(from, Slot::Type, name, span), Ok(Some(_)))
    }

    /// Whether an item declared inside a body may not be called `name` (GRAMMAR 4.5): it is an item of the
    /// package, an import of the file or a name of the prelude, in either namespace.
    pub(crate) fn hides_any_item(&mut self, from: &Viewer, name: &SharedStr, span: Span) -> bool {
        let declared = self.crates.get(from.krate).is_some_and(|map| {
            [Namespace::Type, Namespace::Value]
                .into_iter()
                .any(|namespace| {
                    let mut named = map.named_in_layer(from.package, namespace, name, from);
                    named.next().is_some()
                })
        });
        declared
            || self.hides_item(from, name, span)
            || matches!(self.prelude(from, Slot::Value, name, span), Ok(Some(_)))
    }

    fn is_function_or_constant(&self, def: DefId) -> bool {
        self.crates.definition(def).is_some_and(|definition| {
            matches!(
                definition.kind(),
                DefKind::Function | DefKind::Constant | DefKind::Global
            )
        })
    }

    /// The package `std.prelude`, if there is a `std` crate with one.
    fn prelude(
        &mut self,
        from: &Viewer,
        slot: Slot,
        name: &SharedStr,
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

        let ask = Ask {
            slot,
            name,
            viewer: from,
            span,
        };
        match self.exported(std, prelude, ask, Edge::Glob)? {
            Found::Res(res) => Ok(Some(res)),
            Found::Hidden | Found::Missing => Ok(None),
        }
    }

    /// What `package` offers under `name` to `viewer`: its own items the viewer can see, then the names its
    /// `pub import`s re-export. A re-export is seen with the visibility of the import.
    pub(crate) fn exported(
        &mut self,
        map: &'crates DefMap,
        package: PackageIndex,
        ask: Ask,
        edge: Edge,
    ) -> Result<Found, ResolveFault> {
        let Ask {
            slot,
            name,
            viewer,
            span,
        } = ask;
        let key = (map.krate(), package, slot, name.clone());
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

    /// The package's own items and explicit re-exports, then what its glob re-exports reach.
    fn exported_unguarded(
        &mut self,
        map: &'crates DefMap,
        package: PackageIndex,
        slot: Slot,
        name: &SharedStr,
        viewer: &Viewer,
        span: Span,
    ) -> Result<Found, ResolveFault> {
        let direct = self.direct(map, package, slot, name, viewer)?;
        if matches!(direct, Found::Res(_)) {
            return Ok(direct);
        }
        let mut hidden = direct == Found::Hidden;

        let through_globs = self.through_globs(map, package, slot, name, viewer, &mut hidden)?;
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

    /// What `package` itself has under `name`: an item, or an explicit `pub import` (which beats a glob one,
    /// wherever each is written).
    fn direct(
        &mut self,
        map: &'crates DefMap,
        package: PackageIndex,
        slot: Slot,
        name: &SharedStr,
        viewer: &Viewer,
    ) -> Result<Found, ResolveFault> {
        let mut hidden = false;

        if let Some(namespace) = slot.namespace() {
            let declared = map
                .named_in_layer(package, namespace, name, viewer)
                .next()
                .is_some();
            if let Some(id) = map.lookup(package, namespace, name, viewer).first() {
                return Ok(Found::Res(Res::Definition(*id)));
            }
            hidden |= declared;
        }

        for record in reexports(map, package) {
            let visible =
                reexport_visible(record.import().visibility, map.krate(), package, viewer);
            let importer = viewer_of(record, map.krate());

            for binding in explicit_bindings(record.import()) {
                if binding.bound.str != *name {
                    continue;
                }
                // not bound for a viewer who cannot use it: a broken re-export is not that viewer's fault
                if !visible {
                    hidden = true;
                    continue;
                }
                if let Some(res) = self.bind(&importer, record, &binding, slot)? {
                    return Ok(Found::Res(res));
                }
            }
        }

        Ok(if hidden {
            Found::Hidden
        } else {
            Found::Missing
        })
    }

    /// The distinct items `name` reaches through the glob re-exports of `package`, following globs of globs.
    /// Each package is searched once, however many paths lead to it (review R3): the answer is the union over
    /// everything reachable, so the order and the number of paths do not matter. A package with the name of its
    /// own does not pass its globs on.
    fn through_globs(
        &mut self,
        map: &'crates DefMap,
        package: PackageIndex,
        slot: Slot,
        name: &SharedStr,
        viewer: &Viewer,
        hidden: &mut bool,
    ) -> Result<Vec<Res>, ResolveFault> {
        let mut hits: Vec<Res> = vec![];
        let mut seen: HashSet<(CrateId, PackageIndex, Viewer)> = HashSet::new();
        seen.insert((map.krate(), package, *viewer));
        let mut pending = self.glob_targets(map, package, viewer);

        while let Some((target_map, target, importer)) = pending.pop() {
            if !seen.insert((target_map.krate(), target, importer)) {
                continue;
            }
            let key = (target_map.krate(), target, slot, name.clone());
            if self.stack.contains(&key) {
                continue;
            }

            self.visits += 1;
            self.stack.push(key);
            let direct = self.direct(target_map, target, slot, name, &importer);
            self.stack.pop();

            match direct? {
                Found::Res(res) if !hits.contains(&res) => hits.push(res),
                Found::Res(_) => {}
                Found::Hidden => *hidden = true,
                Found::Missing => {
                    pending.extend(self.glob_targets(target_map, target, &importer));
                }
            }
        }
        Ok(hits)
    }

    /// The packages the `pub import .x.*`s of `package` that `viewer` can see point at, with the file that imports.
    fn glob_targets(
        &mut self,
        map: &'crates DefMap,
        package: PackageIndex,
        viewer: &Viewer,
    ) -> Vec<(&'crates DefMap, PackageIndex, Viewer)> {
        let mut targets = vec![];
        for record in reexports(map, package) {
            let visible =
                reexport_visible(record.import().visibility, map.krate(), package, viewer);
            if !matches!(record.import().target, ImportTarget::Glob) || !visible {
                continue;
            }
            let importer = viewer_of(record, map.krate());
            if let Ok((target_map, target)) = self.glob_target(&importer, record) {
                targets.push((target_map, target, importer));
            }
        }
        targets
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
        let span = record.import().span;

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
            let ask = Ask {
                slot,
                name: &binding.item.str,
                viewer: from,
                span,
            };
            lookup.exported(map, package, ask, Edge::Explicit)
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
        &mut self,
        from: &Viewer,
        record: &ImportRecord,
        prefix: &[Ident],
    ) -> Result<(&'crates DefMap, Option<PackageIndex>), ResolveFault> {
        let current = self.crates.get(from.krate).ok_or_else(|| {
            fault(
                ResolveFaultKind::UnknownCrate {
                    name: "this crate".into(),
                },
                record.import().span,
            )
        })?;

        let (map, mut package) = match &record.import().root {
            ImportRoot::Crate => (current, current.root_package()),
            ImportRoot::Local { .. } => (current, Some(record.package())),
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

        let mut map = map;
        for segment in prefix {
            let parent = package;
            let child = parent.and_then(|parent| map.child_package(parent, &segment.str));
            if let Some(child) = child {
                package = Some(child);
                continue;
            }

            // a package a `pub import` of the parent re-exports counts as its child (review R4)
            if let Some(parent) = parent
                && let Found::Res(Res::Package {
                    krate,
                    package: child,
                }) = self.exported(
                    map,
                    parent,
                    Ask {
                        slot: Slot::Package,
                        name: &segment.str,
                        viewer: from,
                        span: segment.span,
                    },
                    Edge::Explicit,
                )?
                && let Some(child_map) = self.crates.get(krate)
            {
                (map, package) = (child_map, Some(child));
                continue;
            }

            let kind = ResolveFaultKind::UnknownPackage {
                name: boxed(&segment.str),
            };
            return Err(fault(kind, segment.span));
        }
        Ok((map, package))
    }

    /// The package a glob import names.
    pub(crate) fn glob_target(
        &mut self,
        from: &Viewer,
        record: &ImportRecord,
    ) -> Result<(&'crates DefMap, PackageIndex), ResolveFault> {
        let (map, package) = self.walk_packages(from, record, &record.import().segments)?;
        let Some(package) = package else {
            let kind = ResolveFaultKind::UnknownPackage {
                name: boxed(map.crate_name()),
            };
            return Err(fault(kind, record.import().span));
        };
        Ok((map, package))
    }

    /// Every fault of `records`, the imports of a body, and the names they bind that the package already has.
    pub(crate) fn check_block_imports(
        &mut self,
        from: &Viewer,
        records: &[&'crates ImportRecord],
    ) -> (Vec<ResolveFault>, Vec<Ident>) {
        let mut faults = Vec::new();
        let mut bound = Vec::new();
        for record in records {
            if matches!(record.import().target, ImportTarget::Glob) {
                faults.extend(self.glob_target(from, record).err());
                continue;
            }
            for binding in explicit_bindings(record.import()) {
                let failed = Slot::ALL
                    .into_iter()
                    .find_map(|slot| self.bind(from, record, &binding, slot).err());
                faults.extend(failed);
                bound.push(binding.bound.clone());
            }
        }
        (faults, bound)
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

            let resolved = if matches!(record.import().target, ImportTarget::Glob) {
                let package = self.glob_target(&from, record);
                ResolvedImport::Glob(package.map(|(map, package)| Res::Package {
                    krate: map.krate(),
                    package,
                }))
            } else {
                let mut bindings = vec![];
                for binding in explicit_bindings(record.import()) {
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
                record: ImportIndex(index),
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

        // the faults of one place sit together, so a repeat is found among the ones just before it
        faults.sort_by_key(|fault| {
            (
                fault.span.path,
                fault.span.start.line,
                fault.span.start.offset,
                fault.kind.tag(),
            )
        });
        without_repeats(faults)
    }
}

/// The faults without the ones found twice. `faults` is sorted by place, so two equal ones can only be apart by
/// other faults of the same place, however alike those are (the sort key stops at the tag).
pub(crate) fn without_repeats(faults: Vec<ResolveFault>) -> Vec<ResolveFault> {
    let mut kept: Vec<ResolveFault> = Vec::with_capacity(faults.len());
    for fault in faults {
        let repeated = kept
            .iter()
            .rev()
            .take_while(|earlier| earlier.span == fault.span)
            .any(|earlier| earlier.kind == fault.kind);
        if !repeated {
            kept.push(fault);
        }
    }
    kept
}

fn to_resolve_faults(resolution: ImportResolution) -> std::vec::IntoIter<ResolveFault> {
    resolution.into_faults().into_iter()
}
