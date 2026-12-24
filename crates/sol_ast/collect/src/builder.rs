use faults::Faultable;
use std::{
    collections::HashMap,
    path::{Component, Path},
};

use ast::{CrateId, Import, ImportRoot, ImportTarget, TypeNode};
use utils::{collections::shared_str::SharedStr, span::FileId};
use vocab::Ident;

use crate::{
    AliasTarget, ClashingDeclaration, CollectFault, CollectFaultKind, DefId, DefKind, DefMap,
    DefPath, Definition, ImplTarget, ImportRecord, Namespace, NewDefinition, Package, PackageIndex,
    SegmentKind, UnattachedMember, Viewer, map::NameKey,
};

/// Builds a [`DefMap`]. The caller defines in the order the ids should have: files sorted, items in source order.
#[derive(Debug)]
pub struct DefMapBuilder {
    map: DefMap,
    /// How many definitions already have each path, to number the next one.
    path_counts: HashMap<DefPath, u32>,
}

impl DefMapBuilder {
    pub fn new(krate: CrateId, crate_name: SharedStr) -> Self {
        Self {
            map: DefMap {
                krate,
                crate_name,
                packages: vec![],
                definitions: vec![],
                imports: vec![],
                imports_by_package: HashMap::new(),
                impls: vec![],
                unattached: vec![],
                names: HashMap::new(),
                members: HashMap::new(),
                aliases: HashMap::new(),
                impl_targets: HashMap::new(),
            },
            path_counts: HashMap::new(),
        }
    }

    /// The package of `folder` (relative to the crate folder: `src`, `src/net`, `tests`). The same folder always
    /// gives the same index.
    pub fn package(&mut self, folder: &Path) -> PackageIndex {
        if let Some(index) = self.map.package_of_folder(folder) {
            return index;
        }

        let index = PackageIndex(self.map.packages.len() as u32);
        self.map.packages.push(Package {
            index,
            folder: folder.to_path_buf(),
            names: package_names(folder),
        });
        index
    }

    /// An item of a package. Its kind must have a namespace (see [`DefKind::namespace`]).
    pub fn define(&mut self, new: NewDefinition) -> DefId {
        let namespace = new
            .kind
            .namespace()
            .expect("define is for items; a member goes through define_member");

        let package = self.map.package(new.package);
        let mut path = DefPath::new(self.map.crate_name.clone());
        for name in &package.names {
            path = path.child(SegmentKind::Package, name.clone());
        }

        let segment = match namespace {
            crate::Namespace::Type => SegmentKind::Type,
            crate::Namespace::Value => SegmentKind::Value,
        };
        let (package, name) = (new.package, new.name.clone());
        let id = self.push(new, None, path.child(segment, name.clone()));

        self.map
            .names
            .entry(NameKey { package, namespace })
            .or_default()
            .entry(name)
            .or_default()
            .push(id);
        id
    }

    /// A member of `parent`: a field, a variant, a method, a trait method or an associated type. It may be in
    /// another file, or another package, than its parent: a method block can be written next to the code that
    /// needs it (GRAMMAR 2.3).
    pub fn define_member(&mut self, parent: DefId, new: NewDefinition) -> DefId {
        assert!(new.kind.is_member(), "{:?} is not a member", new.kind);
        let path = self
            .path_of(parent)
            .child(SegmentKind::Member(new.kind), new.name.clone());
        let id = self.push(new, Some(parent), path);
        self.map.members.entry(parent).or_default().push(id);
        id
    }

    /// What the `type` declaration `alias` names (see [`AliasTarget`]).
    pub fn define_alias_target(&mut self, alias: DefId, ty: TypeNode, distinct: bool) {
        assert_eq!(
            self.map.definitions[alias.index as usize].kind,
            DefKind::TypeAlias
        );
        self.map.aliases.insert(alias, AliasTarget { ty, distinct });
    }

    /// What the impl block `id` is for (see [`ImplTarget`]).
    pub fn define_impl_target(&mut self, id: DefId, target: ImplTarget) {
        assert_eq!(self.map.definitions[id.index as usize].kind, DefKind::Impl);
        self.map.impl_targets.insert(id, target);
    }

    /// The items called `name` in `package` that a viewer in `file` can see, in id order: what a method block
    /// written in that file can mean by its receiver type.
    pub fn lookup(
        &self,
        package: PackageIndex,
        namespace: Namespace,
        name: &str,
        file: FileId,
    ) -> Vec<DefId> {
        let viewer = Viewer {
            krate: self.map.krate,
            package,
            file,
        };
        self.map.lookup(package, namespace, name, &viewer)
    }

    /// A method or cast whose receiver is not a type of its own package. `receiver_text` is the receiver as it is
    /// written; it makes the path (`app.int::abs`). See [`UnattachedMember`].
    pub fn define_unattached_member(
        &mut self,
        receiver_text: SharedStr,
        receiver: TypeNode,
        new: NewDefinition,
    ) -> DefId {
        assert!(new.kind.is_member(), "{:?} is not a member", new.kind);
        let path = self
            .package_path(new.package)
            .child(SegmentKind::Type, receiver_text)
            .child(SegmentKind::Member(new.kind), new.name.clone());
        let id = self.push(new, None, path);
        self.map.unattached.push(UnattachedMember { id, receiver });
        id
    }

    /// An impl block. It has no name and is in no namespace; it is listed in [`DefMap::impls`].
    pub fn define_impl(&mut self, parent: Option<DefId>, new: NewDefinition) -> DefId {
        assert_eq!(new.kind, DefKind::Impl, "define_impl is for impl blocks");
        let base = match parent {
            Some(parent) => self.path_of(parent),
            None => self.package_path(new.package),
        };
        let path = base.child(SegmentKind::Impl, SharedStr::new(""));
        let id = self.push(new, parent, path);
        self.map.impls.push(id);
        id
    }

    pub fn add_import(&mut self, package: PackageIndex, file: FileId, import: Import) {
        let index = self.map.imports.len();
        self.map
            .imports_by_package
            .entry(package)
            .or_default()
            .push(index);
        self.map.imports.push(ImportRecord {
            package,
            file,
            import,
        });
    }

    /// The finished map and the faults found in it: a name defined twice in one package where both definitions can
    /// be seen from one file. It is reported at the later definition, whether or not anything uses the name.
    pub fn finish(self) -> (DefMap, Vec<CollectFault>) {
        let map = self.map;
        let mut faults = duplicate_items(&map);
        faults.extend(duplicate_members(&map));
        faults.extend(package_item_clashes(&map));
        sort_by_position(&mut faults);
        (map, faults)
    }

    fn push(&mut self, new: NewDefinition, parent: Option<DefId>, path: DefPath) -> DefId {
        let count = self.path_counts.entry(path.clone()).or_insert(0);
        let path = path.with_last_disambiguator(*count);
        *count += 1;

        let id = DefId {
            krate: self.map.krate,
            index: self.map.definitions.len() as u32,
        };
        self.map.definitions.push(Definition {
            id,
            kind: new.kind,
            name: new.name,
            visibility: new.visibility,
            package: new.package,
            file: new.file,
            span: new.span,
            parent,
            path,
        });
        id
    }

    fn path_of(&self, id: DefId) -> DefPath {
        self.map.definitions[id.index as usize].path.clone()
    }

    fn package_path(&self, package: PackageIndex) -> DefPath {
        let mut path = DefPath::new(self.map.crate_name.clone());
        for name in &self.map.package(package).names {
            path = path.child(SegmentKind::Package, name.clone());
        }
        path
    }
}

/// `src` is the root package and has no name; `src/net/tcp` is `[net, tcp]`; `tests` is a package of its own.
fn package_names(folder: &Path) -> Vec<SharedStr> {
    let mut parts = folder.components().filter_map(|component| match component {
        Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
        _ => None,
    });

    match parts.next().as_deref() {
        Some("src") => parts.map(|part| SharedStr::new(&part)).collect(),
        Some(first) => std::iter::once(first.to_string())
            .chain(parts)
            .map(|part| SharedStr::new(&part))
            .collect(),
        None => vec![],
    }
}

fn duplicate_items(map: &DefMap) -> Vec<CollectFault> {
    let mut faults = vec![];

    for (key, names) in &map.names {
        for ids in names.values().filter(|ids| ids.len() > 1) {
            for id in ids.iter().skip(1) {
                let later = &map.definitions[id.index as usize];
                // one package is one namespace: every file sees every item (no modifier is the package)
                let first = &map.definitions[ids[0].index as usize];
                faults.push(CollectFault::new_error(
                    CollectFaultKind::DuplicateItem {
                        name: later.name.to_string().into_boxed_str(),
                        namespace: Some(key.namespace),
                        first: first.span,
                    },
                    later.span,
                ));
            }
        }
    }

    sort_by_position(&mut faults);
    faults
}

/// Two members of one owner with one name (GRAMMAR 2, O147): fields, variants, methods and trait items, whatever
/// their visibility and wherever they are written. Casts are told apart by their types, not their names.
/// A field and a method of one name is a different fault, `FieldMethodClash`.
fn duplicate_members(map: &DefMap) -> Vec<CollectFault> {
    let mut faults = vec![];

    for members in map.members.values() {
        let mut first_of: HashMap<(bool, &str), &Definition> = HashMap::new();
        for id in members {
            let member = &map.definitions[id.index as usize];
            if member.kind == DefKind::Cast {
                continue;
            }

            // fields have a namespace of their own: a field and a method may share a name here
            let is_field = member.kind == DefKind::Field;
            let Some(first) = first_of.insert((is_field, &member.name), member) else {
                continue;
            };
            faults.push(CollectFault::new_error(
                CollectFaultKind::DuplicateItem {
                    name: member.name.to_string().into_boxed_str(),
                    namespace: None,
                    first: first.span,
                },
                member.span,
            ));
            // the first one stays the one the later ones are compared with
            first_of.insert((is_field, &member.name), first);
        }
    }

    faults
}

fn sort_by_position(faults: &mut [CollectFault]) {
    faults.sort_by_key(|fault| {
        (
            fault.span.path,
            fault.span.start.line,
            fault.span.start.offset,
        )
    });
}

/// An item or an explicit import binding that has the name of a child package of its own package. Visibility does
/// not matter: a path segment must mean one thing. Globs are exempt here, resolve checks them once it knows what
/// they bring in.
fn package_item_clashes(map: &DefMap) -> Vec<CollectFault> {
    let mut faults = vec![];

    for package in map.packages() {
        let children: Vec<&str> = map
            .child_packages(package.index)
            .filter_map(|child| map.package(child).names.last())
            .map(|name| &**name)
            .collect();
        if children.is_empty() {
            continue;
        }

        let clash = |name: &str, declared, span| {
            children.contains(&name).then(|| {
                CollectFault::new_error(
                    CollectFaultKind::PackageItemClash {
                        name: name.into(),
                        declared,
                    },
                    span,
                )
            })
        };

        for definition in map.named_definitions() {
            if definition.package == package.index && definition.kind.is_item() {
                faults.extend(clash(
                    &definition.name,
                    ClashingDeclaration::Item,
                    definition.span,
                ));
            }
        }

        for record in map
            .imports()
            .iter()
            .filter(|record| record.package == package.index)
        {
            for (binding, path) in import_bindings(&record.import) {
                if denotes_child_package(&record.import, &path, package, &binding.str) {
                    continue;
                }
                faults.extend(clash(
                    &binding.str,
                    ClashingDeclaration::ImportBinding,
                    binding.span,
                ));
            }
        }
    }

    faults
}

/// The names an import puts in scope, as written (the alias if there is one), each with the full path it names.
/// A glob has none.
fn import_bindings(import: &Import) -> Vec<(&Ident, Vec<&str>)> {
    let prefix = || import.segments.iter().map(|segment| &*segment.str);

    match &import.target {
        ImportTarget::Glob => vec![],
        // the last segment of a package import is the name itself
        ImportTarget::Package { name } => {
            vec![(import.alias.as_ref().unwrap_or(name), prefix().collect())]
        }
        ImportTarget::Items { items, .. } => items
            .iter()
            .map(|item| {
                let path = prefix().chain(std::iter::once(&*item.name.str)).collect();
                (item.alias.as_ref().unwrap_or(&item.name), path)
            })
            .collect(),
    }
}

/// Does the import bind the child package `child` of `package` itself? Then the name means the package either way,
/// and the import is how a file opts in to naming it without a path (a bare name is never a package unless an
/// import bound it). Decided from the words alone: the path must be exactly `package` and `child`, inside this crate.
fn denotes_child_package(import: &Import, path: &[&str], package: &Package, child: &str) -> bool {
    let mut absolute: Vec<&str> = match import.root {
        ImportRoot::Crate => vec![],
        ImportRoot::Local { .. } => package.names.iter().map(|name| &**name).collect(),
        ImportRoot::External(_) => return false,
    };
    absolute.extend(path);

    let own = package.names.len();
    absolute.len() == own + 1
        && absolute[..own]
            .iter()
            .zip(&package.names)
            .all(|(a, b)| *a == &**b)
        && absolute[own] == child
}
