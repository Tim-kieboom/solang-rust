use faults::Faultable;
use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path},
};

use ast::{BodyId, CrateId, Import, ImportRoot, ImportTarget, TypeNode};
use utils::collections::array::Arr;
use utils::{
    collections::{shared_str::SharedStr, vec_map::VecMap},
    span::{FileId, Span},
};
use vocab::Ident;

use crate::{
    AliasTarget, ClashingDeclaration, CollectFault, CollectFaultKind, DefId, DefKind, DefMap,
    DefPath, Definition, ImplTarget, ImportRecord, ItemKind, MemberKind, Namespace, NewDefinition,
    Package, PackageIndex, SegmentKind, UnattachedMember, Viewer,
};

/// Builds a [`DefMap`]. The caller defines in the order the ids should have: files sorted, items in source order.
#[derive(Debug)]
pub struct DefMapBuilder {
    map: DefMap,
    /// How many definitions already have each path, to number the next one.
    path_counts: HashMap<DefPath, u32>,
    /// Faults of the builder's own use, see [`CollectFaultKind::Internal`].
    faults: Vec<CollectFault>,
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
                imports_by_package: VecMap::new(),
                impls: vec![],
                unattached: vec![],
                names: VecMap::new(),
                test_files: Default::default(),
                members: HashMap::new(),
                aliases: HashMap::new(),
                impl_targets: HashMap::new(),
                locals: HashMap::new(),
                block_imports: HashMap::new(),
                member_generics: HashMap::new(),
                nested: HashMap::new(),
            },
            path_counts: HashMap::new(),
            faults: vec![],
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

    /// An item of a package.
    pub fn define(&mut self, new: NewDefinition<ItemKind>) -> DefId {
        let namespace = new.kind.namespace();
        let path = self.package_path(new.package);
        let segment = match namespace {
            crate::Namespace::Type => SegmentKind::Type,
            crate::Namespace::Value => SegmentKind::Value,
        };
        let (package, name) = (new.package, new.name.clone());
        let id = self.push(new, None, path.child(segment, name.clone()));

        self.map
            .names
            .get_mut_or_default(package)
            .of_mut(namespace)
            .entry(name)
            .or_default()
            .push(id);
        id
    }

    /// A type declared inside the body `block`: it is found by name only there.
    pub fn define_local(&mut self, block: BodyId, new: NewDefinition<ItemKind>) -> DefId {
        let path = self.package_path(new.package);
        let name = new.name.clone();
        let id = self.push(new, None, path.child(SegmentKind::Type, name.clone()));

        let names = self.map.locals.entry(block).or_default();
        names.entry(name).or_default().push(id);
        id
    }

    /// A type declared in the block of `owner` (GRAMMAR 2.11): it is found by name only through it.
    pub fn define_member_type(&mut self, owner: DefId, new: NewDefinition<ItemKind>) -> DefId {
        let base = match self.path_of(owner) {
            Some(path) => path,
            None => {
                self.unknown_parent(owner);
                self.package_path(new.package)
            }
        };
        let path = base.child(SegmentKind::Type, new.name.clone());
        let id = self.push(new, Some(owner), path);
        self.map.members.entry(owner).or_default().push(id);
        id
    }

    /// Says how many type parameters the member type `id` has from its owner.
    pub fn set_member_generics(&mut self, id: DefId, count: usize) {
        self.map.member_generics.insert(id, count);
    }

    /// The member type of `owner` called `name`.
    pub fn member_type(&self, owner: DefId, name: &str) -> Option<DefId> {
        self.map.members_of(owner).iter().copied().find(|id| {
            self.map.member_generics.contains_key(id)
                && &*self.map.definitions[id.index as usize].name == name
        })
    }

    /// An associated type that an impl gives to `owner` may not have the name of a member type of it.
    pub fn check_against_member_type(&mut self, owner: DefId, name: &Ident, span: Span) {
        let Some(member) = self.member_type(owner, name.as_str()) else {
            return;
        };
        let first = self.map.definitions[member.index as usize].span;
        let kind = CollectFaultKind::DuplicateItem {
            name: name.as_str().into(),
            namespace: None,
            first,
        };
        let fault = CollectFault::new_error(kind, span).with_label(first, FIRST_DEFINED);
        self.faults.push(fault);
    }

    /// The type `block` declares under `name`, see [`DefMap::local`].
    pub fn local(&self, block: BodyId, name: &str) -> Option<DefId> {
        self.map.local(block, name)
    }

    /// Says what the `type` declaration `id` names.
    pub fn set_alias(&mut self, id: DefId, ty: TypeNode, distinct: bool) {
        self.map.aliases.insert(id, AliasTarget { ty, distinct });
    }

    /// A member of `parent`: a field, a variant, a method, a trait method or an associated type. It may be in
    /// another file, or another package, than its parent: a method block can be written next to the code that
    /// needs it (GRAMMAR 2.3).
    ///
    /// A `parent` that is not a definition of this map is a fault ([`CollectFaultKind::Internal`]), and the member
    /// is then defined without an owner.
    pub fn define_member(&mut self, parent: DefId, new: NewDefinition<MemberKind>) -> DefId {
        let Some(parent_path) = self.path_of(parent) else {
            return self.orphan_member(parent, new);
        };

        let path = parent_path.child(SegmentKind::Member(new.kind.into()), new.name.clone());
        let id = self.push(new, Some(parent), path);
        self.map.members.entry(parent).or_default().push(id);
        id
    }

    /// A `type` declaration, with what it names (see [`AliasTarget`]). An item of the type namespace.
    pub fn define_alias(&mut self, new: NewDefinition<()>, ty: TypeNode, distinct: bool) -> DefId {
        let id = self.define(new.with_kind(ItemKind::TypeAlias));
        self.set_alias(id, ty, distinct);
        id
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
        new: NewDefinition<MemberKind>,
    ) -> DefId {
        let path = self
            .package_path(new.package)
            .child(SegmentKind::Type, receiver_text)
            .child(SegmentKind::Member(new.kind.into()), new.name.clone());
        let id = self.push(new, None, path);
        self.map.unattached.push(UnattachedMember {
            id,
            receiver,
            block_generics: Arr::new(),
        });
        id
    }

    /// The names in front of the head of the block that the unattached member `id` is written in.
    pub fn set_block_generics(&mut self, id: DefId, generics: Arr<Ident>) {
        if let Some(member) = self.map.unattached.iter_mut().rev().find(|it| it.id == id) {
            member.block_generics = generics;
        }
    }

    /// An impl block, with what it is for (see [`ImplTarget`]). It has no name and is in no namespace; it is listed
    /// in [`DefMap::impls`]. An unknown `parent` is a fault, as for [`Self::define_member`].
    pub fn define_impl(
        &mut self,
        parent: Option<DefId>,
        new: NewDefinition<()>,
        target: ImplTarget,
    ) -> DefId {
        let owner = parent.and_then(|parent| self.path_of(parent).map(|path| (parent, path)));
        if let (Some(parent), None) = (parent, &owner) {
            self.unknown_parent(parent);
        }

        let (parent, base) = match owner {
            Some((parent, path)) => (Some(parent), path),
            None => (None, self.package_path(new.package)),
        };
        let path = base.child(SegmentKind::Impl, SharedStr::new(""));
        let id = self.push(new.with_kind(DefKind::Impl), parent, path);
        self.map.impls.push(id);
        self.map.impl_targets.insert(id, target);
        id
    }

    /// An import written in the body `block`, which spans `span`.
    pub fn add_block_import(
        &mut self,
        block: BodyId,
        span: Span,
        package: PackageIndex,
        file: FileId,
        import: Import,
    ) {
        let (_, imports) = self
            .map
            .block_imports
            .entry(block)
            .or_insert_with(|| (span, Vec::new()));
        imports.push(ImportRecord {
            package,
            file,
            import,
        });
    }

    pub fn test_file(&mut self, file: FileId) {
        self.map.test_files.insert(file);
    }

    pub fn add_import(&mut self, package: PackageIndex, file: FileId, import: Import) {
        let index = self.map.imports.len();
        self.map
            .imports_by_package
            .get_mut_or_default(package)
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
        let mut faults = self.faults;
        faults.extend(duplicate_items(&map));
        faults.extend(duplicate_members(&map));
        faults.extend(package_item_clashes(&map));
        sort_by_position(&mut faults);
        (map, faults)
    }

    fn push<K: Into<DefKind>>(
        &mut self,
        new: NewDefinition<K>,
        parent: Option<DefId>,
        path: DefPath,
    ) -> DefId {
        let count = self.path_counts.entry(path.clone()).or_insert(0);
        let path = path.with_last_disambiguator(*count);
        *count += 1;

        let id = DefId {
            krate: self.map.krate,
            index: self.map.definitions.len() as u32,
            body: None,
        };
        self.map.definitions.push(Definition {
            id,
            kind: new.kind.into(),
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

    /// The path of a definition of this map; `None` for an id that is not one.
    fn path_of(&self, id: DefId) -> Option<DefPath> {
        if id.krate != self.map.krate {
            return None;
        }
        let definition = self.map.definitions.get(id.index as usize)?;
        Some(definition.path.clone())
    }

    fn unknown_parent(&mut self, parent: DefId) {
        let text = format!("{parent:?} is not a definition of this map");
        let fault = CollectFault::new_empty_span(CollectFaultKind::Internal(text.into()));
        self.faults.push(fault);
    }

    /// A member whose owner is not known: reported, and defined in its package so that it is not lost.
    fn orphan_member(&mut self, parent: DefId, new: NewDefinition<MemberKind>) -> DefId {
        self.unknown_parent(parent);
        let path = self
            .package_path(new.package)
            .child(SegmentKind::Member(new.kind.into()), new.name.clone());
        self.push(new, None, path)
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

const NAMESPACES: [Namespace; 2] = [Namespace::Type, Namespace::Value];

/// What is said at the earlier of two definitions of one name.
const FIRST_DEFINED: &str = "first defined here";

fn duplicate_items(map: &DefMap) -> Vec<CollectFault> {
    let mut faults = vec![];

    for names in map.names.values() {
        for (namespace, ids) in NAMESPACES.into_iter().flat_map(|namespace| {
            names
                .of(namespace)
                .values()
                .filter(|ids| ids.len() > 1)
                .map(move |ids| (namespace, ids))
        }) {
            // the item of the package is the first one, so that the one of a test file is reported
            let mut ids = ids.clone();
            ids.sort_by_key(|id| map.is_test_file(map.definitions[id.index as usize].span.path));
            for id in ids.iter().skip(1) {
                let later = &map.definitions[id.index as usize];
                // one package is one namespace: every file sees every item (no modifier is the package)
                let first = &map.definitions[ids[0].index as usize];
                let kind = CollectFaultKind::DuplicateItem {
                    name: later.name.to_string().into_boxed_str(),
                    namespace: Some(namespace),
                    first: first.span,
                };
                let fault = CollectFault::new_error(kind, later.span);
                faults.push(fault.with_label(first.span, FIRST_DEFINED));
            }
        }
    }

    faults
}

/// Two members of one owner with one name (GRAMMAR 2, O147): fields, variants, methods and trait items, whatever
/// their visibility and wherever they are written. Casts are told apart by their types, not their names.
/// A field and a method may share a name (O180).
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
            let kind = CollectFaultKind::DuplicateItem {
                name: member.name.to_string().into_boxed_str(),
                namespace: None,
                first: first.span,
            };
            let fault = CollectFault::new_error(kind, member.span);
            faults.push(fault.with_label(first.span, FIRST_DEFINED));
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
    // the names of the child packages of each package, once: a definition or an import then costs one lookup
    let mut children: VecMap<PackageIndex, HashSet<&str>> = VecMap::new();
    for package in map.packages() {
        let names: HashSet<&str> = map
            .child_packages(package.index)
            .filter_map(|child| map.package(child).names.last())
            .map(|name| &**name)
            .collect();
        if !names.is_empty() {
            children.insert(package.index, names);
        }
    }
    if children.is_empty() {
        return vec![];
    }

    let clash = |package: PackageIndex, name: &str, declared, span| {
        let names = children.get(package)?;
        names.contains(name).then(|| {
            CollectFault::new_error(
                CollectFaultKind::PackageItemClash {
                    name: name.into(),
                    declared,
                },
                span,
            )
        })
    };

    let mut faults = vec![];
    for definition in map.named_definitions() {
        if definition.kind.is_item() {
            faults.extend(clash(
                definition.package,
                &definition.name,
                ClashingDeclaration::Item,
                definition.span,
            ));
        }
    }

    for record in map.imports() {
        let Some(package) = children
            .contains(record.package)
            .then(|| map.package(record.package))
        else {
            continue;
        };
        for (binding, path) in import_bindings(&record.import) {
            if denotes_child_package(&record.import, &path, package, &binding.str) {
                continue;
            }
            faults.extend(clash(
                record.package,
                &binding.str,
                ClashingDeclaration::ImportBinding,
                binding.span,
            ));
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
