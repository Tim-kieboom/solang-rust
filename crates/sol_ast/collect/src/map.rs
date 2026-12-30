use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use ast::{BodyId, CrateId, Import, TypeNode, Visibility};
use utils::collections::array::Arr;
use utils::{
    collections::{
        shared_str::SharedStr,
        vec_map::{VecMap, VecMapIndex},
    },
    span::{FileId, Span},
};
use vocab::Ident;

use crate::{DefId, DefKind, DefPath, Definition, Namespace};

/// A package of the crate: a folder, relative to the crate folder (`src`, `src/net`, `tests`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PackageIndex(pub(crate) u32);

impl VecMapIndex for PackageIndex {
    fn new_index(value: usize) -> Self {
        Self(value as u32)
    }

    fn index(&self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone)]
pub struct Package {
    pub(crate) index: PackageIndex,
    pub(crate) folder: PathBuf,
    /// The folder names below the root package: empty for `src`, `[net]` for `src/net`.
    pub(crate) names: Vec<SharedStr>,
}

/// Who is asking: what a name can be seen from is decided by the file, the package and the crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Viewer {
    pub krate: CrateId,
    pub package: PackageIndex,
    pub file: FileId,
}

impl Viewer {
    /// Can this viewer use something of `visibility` that belongs to `package` of `krate`? The one rule of
    /// visibility (GRAMMAR 2: no modifier is the package, there is no file level); resolve calls it for
    /// re-exports too. `PubThis` is the leftover of `pub(this)` (O132) and means the package. Package indexes
    /// only mean something inside one crate, so a viewer of another crate sees `pub` only.
    pub fn can_see(&self, visibility: Visibility, krate: CrateId, package: PackageIndex) -> bool {
        let same_crate = self.krate == krate;
        match visibility {
            Visibility::Private | Visibility::PubThis => same_crate && self.package == package,
            Visibility::PubCrate => same_crate,
            Visibility::Pub => true,
        }
    }
}

/// An `import` as the parser read it. Collect keeps it as it is; resolving it is the next stage. Imports are per
/// file: an import in one file brings nothing into another.
#[derive(Debug, Clone)]
pub struct ImportRecord {
    pub(crate) package: PackageIndex,
    pub(crate) file: FileId,
    pub(crate) import: Import,
}

impl ImportRecord {
    pub fn package(&self) -> PackageIndex {
        self.package
    }

    pub fn file(&self) -> FileId {
        self.file
    }

    pub fn import(&self) -> &Import {
        &self.import
    }
}

/// A method or cast whose receiver type is not in its own package, or is no named type at all (`int::{ .. }`).
/// Collect cannot say what it belongs to without reading the imports, so it keeps the receiver as written and
/// the next stage attaches it.
#[derive(Debug, Clone)]
pub struct UnattachedMember {
    pub(crate) id: DefId,
    pub(crate) receiver: TypeNode,
    pub(crate) block_generics: Arr<Ident>,
}

impl UnattachedMember {
    pub fn id(&self) -> DefId {
        self.id
    }

    /// The receiver as written.
    pub fn receiver(&self) -> &TypeNode {
        &self.receiver
    }

    /// What stands in front of the head, `<T> [..]T::{`; empty for the rest.
    pub fn block_generics(&self) -> &[Ident] {
        &self.block_generics
    }
}

/// What a `type` declaration names: a plain alias is the same type as its target, a `distinct` one is a new type
/// (GRAMMAR 2.10). Collect keeps the target as written; the next stage says what it is.
#[derive(Debug, Clone)]
pub struct AliasTarget {
    pub(crate) ty: TypeNode,
    pub(crate) distinct: bool,
}

impl AliasTarget {
    pub fn ty(&self) -> &TypeNode {
        &self.ty
    }

    pub fn is_distinct(&self) -> bool {
        self.distinct
    }
}

/// What an `impl` block is for, kept as written: the type it belongs to and the traits it implements. Collect
/// does not look the types up; the stage that checks traits does.
#[derive(Debug, Clone)]
pub struct ImplTarget {
    pub(crate) receiver: TypeNode,
    /// The receiver as sol writes it, for the printer.
    pub(crate) receiver_text: SharedStr,
    pub(crate) traits: Vec<TypeNode>,
}

impl ImplTarget {
    pub fn new(receiver: TypeNode, receiver_text: SharedStr, traits: Vec<TypeNode>) -> Self {
        Self {
            receiver,
            receiver_text,
            traits,
        }
    }

    pub fn receiver(&self) -> &TypeNode {
        &self.receiver
    }

    pub fn receiver_text(&self) -> &SharedStr {
        &self.receiver_text
    }

    pub fn traits(&self) -> &[TypeNode] {
        &self.traits
    }
}

/// The items of one package by name, per namespace.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names {
    types: HashMap<SharedStr, Vec<DefId>>,
    values: HashMap<SharedStr, Vec<DefId>>,
}

impl Names {
    pub(crate) fn of(&self, namespace: Namespace) -> &HashMap<SharedStr, Vec<DefId>> {
        match namespace {
            Namespace::Type => &self.types,
            Namespace::Value => &self.values,
        }
    }

    pub(crate) fn of_mut(&mut self, namespace: Namespace) -> &mut HashMap<SharedStr, Vec<DefId>> {
        match namespace {
            Namespace::Type => &mut self.types,
            Namespace::Value => &mut self.values,
        }
    }
}

/// Every definition of one crate.
#[derive(Debug, Clone)]
pub struct DefMap {
    pub(crate) krate: CrateId,
    pub(crate) crate_name: SharedStr,
    pub(crate) packages: Vec<Package>,
    pub(crate) definitions: Vec<Definition>,
    pub(crate) imports: Vec<ImportRecord>,
    /// Indexes into `imports`, per package, so a lookup does not read the imports of every other package.
    pub(crate) imports_by_package: VecMap<PackageIndex, Vec<usize>>,
    pub(crate) impls: Vec<DefId>,
    pub(crate) unattached: Vec<UnattachedMember>,
    pub(crate) names: VecMap<PackageIndex, Names>,
    pub(crate) test_files: HashSet<FileId>,
    pub(crate) members: HashMap<DefId, Vec<DefId>>,
    pub(crate) aliases: HashMap<DefId, AliasTarget>,
    pub(crate) impl_targets: HashMap<DefId, ImplTarget>,
    /// the types declared inside each body, by name: they are in no package (GRAMMAR 4.5)
    pub(crate) locals: HashMap<BodyId, HashMap<SharedStr, Vec<DefId>>>,
    /// the imports written in each body, with the span of the body
    pub(crate) block_imports: HashMap<BodyId, (Span, Vec<ImportRecord>)>,
    /// the member types (GRAMMAR 2.11), with the number of type parameters they have from their owner
    pub(crate) member_generics: HashMap<DefId, usize>,
    /// the functions declared inside bodies, added once the bodies are read
    pub(crate) nested: HashMap<DefId, Definition>,
}

impl Package {
    pub fn index(&self) -> PackageIndex {
        self.index
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder names below the root package: empty for `src`, `[net]` for `src/net`.
    pub fn names(&self) -> &[SharedStr] {
        &self.names
    }
}

impl DefMap {
    pub fn krate(&self) -> CrateId {
        self.krate
    }

    pub fn crate_name(&self) -> &SharedStr {
        &self.crate_name
    }

    pub fn packages(&self) -> &[Package] {
        &self.packages
    }

    pub fn package(&self, index: PackageIndex) -> &Package {
        &self.packages[index.0 as usize]
    }

    /// The package of the `src` folder: the one without names. A crate without one has no root package.
    pub fn root_package(&self) -> Option<PackageIndex> {
        self.package_by_names(&[])
    }

    /// The package whose folder names are exactly `names`: `[]` is the root package, `["net", "tcp"]` is `src/net/tcp`.
    pub fn package_by_names(&self, names: &[&str]) -> Option<PackageIndex> {
        self.packages
            .iter()
            .find(|package| same_names(&package.names, names))
            .map(|package| package.index)
    }

    /// The package one folder below `parent` called `name`. A folder without `.sol` files is no package, so
    /// `src/net/tcp` is not reachable through `net` when `src/net` has no files of its own.
    pub fn child_package(&self, parent: PackageIndex, name: &str) -> Option<PackageIndex> {
        self.child_packages(parent).find(|child| {
            let names = &self.package(*child).names;
            names.last().is_some_and(|last| &**last == name)
        })
    }

    /// The packages one folder below `parent`, in the order they were made.
    pub fn child_packages(&self, parent: PackageIndex) -> impl Iterator<Item = PackageIndex> + '_ {
        let parent_names = &self.package(parent).names;
        self.packages
            .iter()
            .filter(move |package| {
                package.names.len() == parent_names.len() + 1
                    && package.names[..parent_names.len()] == parent_names[..]
            })
            .map(|package| package.index)
    }

    pub fn package_of_folder(&self, folder: &Path) -> Option<PackageIndex> {
        self.packages
            .iter()
            .find(|package| package.folder == folder)
            .map(|package| package.index)
    }

    /// Every definition, in id order.
    pub fn definitions(&self) -> &[Definition] {
        &self.definitions
    }

    /// `None` for an id of another crate or one that does not exist.
    pub fn definition(&self, id: DefId) -> Option<&Definition> {
        if id.krate != self.krate {
            return None;
        }
        if id.body.is_some() {
            return self.nested.get(&id);
        }
        self.definitions.get(id.index as usize)
    }

    /// The type that the body `block` itself declares under `name`; of two, which is a fault, the first.
    pub fn local(&self, block: BodyId, name: &str) -> Option<DefId> {
        self.locals.get(&block)?.get(name)?.first().copied()
    }

    /// For a member type, the number of type parameters it has from its owner.
    pub fn member_generics(&self, id: DefId) -> Option<usize> {
        self.member_generics.get(&id).copied()
    }

    /// The imports the body `block` itself writes.
    pub fn block_imports(&self, block: BodyId) -> &[ImportRecord] {
        match self.block_imports.get(&block) {
            Some((_, imports)) => imports,
            None => &[],
        }
    }

    /// The imports of every body that `at` is in, the outermost body first.
    pub fn imports_around(&self, at: Span) -> Vec<&ImportRecord> {
        let start = (at.start.line, at.start.offset);
        let end = (at.end.line, at.end.offset);
        let mut around: Vec<_> = self
            .block_imports
            .values()
            .filter(|(body, _)| {
                body.path == at.path
                    && (body.start.line, body.start.offset) <= start
                    && end <= (body.end.line, body.end.offset)
            })
            .collect();
        around.sort_by_key(|(body, _)| (body.start.line, body.start.offset));
        around
            .into_iter()
            .flat_map(|(_, imports)| imports)
            .collect()
    }

    /// Says that `id`, a [`DefId::nested`], is a function called `name`. It sees what the definition around it
    /// sees, is a member of nothing and is found by no name.
    pub fn define_nested(&mut self, id: DefId, name: &str) {
        let Some(owner) = self.definitions.get(id.index as usize) else {
            return;
        };
        let definition = Definition {
            id,
            kind: DefKind::Function,
            name: SharedStr::new(format!("{}.{name}", &*owner.name).as_str()),
            parent: None,
            ..owner.clone()
        };
        self.nested.insert(id, definition);
    }

    pub fn path(&self, id: DefId) -> Option<&DefPath> {
        self.definition(id).map(|definition| &definition.path)
    }

    pub fn imports(&self) -> &[ImportRecord] {
        &self.imports
    }

    /// The imports written in `package`, in source order.
    pub fn imports_in(&self, package: PackageIndex) -> impl Iterator<Item = &ImportRecord> {
        self.imports_by_package
            .get(package)
            .into_iter()
            .flatten()
            .map(|index| &self.imports[*index])
    }

    /// The impl blocks, in id order. They are in no namespace. An impl block of a type of its own package is
    /// a child of that type (`app.Point::{impl#0}`), any other is a child of the package.
    pub fn impls(&self) -> &[DefId] {
        &self.impls
    }

    /// The methods and casts that no type of their own package claimed, in id order.
    pub fn unattached(&self) -> &[UnattachedMember] {
        &self.unattached
    }

    /// The receiver and the traits of the impl block `id`. `None` for anything that is not one.
    pub fn impl_target(&self, id: DefId) -> Option<&ImplTarget> {
        self.impl_targets.get(&id)
    }

    /// What the `type` declaration `alias` names. `None` for anything that is not one.
    pub fn alias_target(&self, alias: DefId) -> Option<&AliasTarget> {
        self.aliases.get(&alias)
    }

    /// The members of `parent` (fields, variants, methods, ..) in the order they were defined.
    pub fn members_of(&self, parent: DefId) -> &[DefId] {
        self.members.get(&parent).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The items called `name` in `package` that `viewer` can see. More than one means a
    /// [`CollectFaultKind::DuplicateItem`](crate::CollectFaultKind::DuplicateItem) was reported.
    pub fn lookup(
        &self,
        package: PackageIndex,
        namespace: Namespace,
        name: &str,
        viewer: &Viewer,
    ) -> Vec<DefId> {
        self.named(package, namespace, name)
            .iter()
            .copied()
            .filter(|id| self.is_visible(*id, viewer))
            .collect()
    }

    /// The items called `name` in `package`, whoever can see them, in id order.
    pub fn named(&self, package: PackageIndex, namespace: Namespace, name: &str) -> &[DefId] {
        self.names
            .get(package)
            .and_then(|names| names.of(namespace).get(name))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The names of `package` in `namespace`, sorted.
    pub fn names_in(&self, package: PackageIndex, namespace: Namespace) -> Vec<SharedStr> {
        let mut names: Vec<SharedStr> = self
            .names
            .get(package)
            .map(|names| names.of(namespace).keys().cloned().collect())
            .unwrap_or_default();
        names.sort_by(|left, right| str::cmp(left, right));
        names
    }

    fn is_visible(&self, id: DefId, viewer: &Viewer) -> bool {
        self.definition(id).is_some_and(|definition| {
            definition.is_visible_to(viewer) && self.in_layer_of(definition, viewer)
        })
    }

    fn in_layer_of(&self, definition: &Definition, viewer: &Viewer) -> bool {
        !self.is_test_file(definition.span.path)
            || viewer.krate == self.krate && self.is_test_file(viewer.file)
    }

    pub(crate) fn is_test_file(&self, file: FileId) -> bool {
        self.test_files.contains(&file)
    }

    /// [`DefMap::named`], without the items of a layer that `viewer` does not see.
    pub fn named_in_layer(
        &self,
        package: PackageIndex,
        namespace: Namespace,
        name: &str,
        viewer: &Viewer,
    ) -> impl Iterator<Item = DefId> {
        self.named(package, namespace, name)
            .iter()
            .copied()
            .filter(move |&id| {
                self.definition(id)
                    .is_some_and(|definition| self.in_layer_of(definition, viewer))
            })
    }

    /// Items and members only, no impl blocks.
    pub fn named_definitions(&self) -> impl Iterator<Item = &Definition> {
        self.definitions
            .iter()
            .filter(|definition| definition.kind != DefKind::Impl)
    }
}

fn same_names(package: &[SharedStr], names: &[&str]) -> bool {
    package.len() == names.len()
        && package
            .iter()
            .zip(names)
            .all(|(package_name, name)| &**package_name == *name)
}
