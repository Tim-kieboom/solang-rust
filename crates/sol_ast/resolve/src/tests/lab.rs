//! A tiny way to write a crate for a test: packages, files, definitions and imports, no parser.

use std::path::Path;
use utils::span::SourceMap;

use ast::{
    AstContext, CrateId, Import, ImportItem, ImportRoot, ImportTarget, TypeNode, Visibility,
};
use collect::{DefId, DefKind, DefMap, DefMapBuilder, NewDefinition, PackageIndex, Viewer};
use utils::{
    collections::{array::Arr, shared_str::SharedStr},
    span::FileId,
};
use vocab::Ident;

use super::line;
use crate::Crates;

pub(crate) struct Lab {
    pub(crate) krate: CrateId,
    builder: DefMapBuilder,
    files: SourceMap,
}

impl Lab {
    pub(crate) fn new(krate: CrateId, name: &str) -> Self {
        Self {
            krate,
            builder: DefMapBuilder::new(krate, SharedStr::new(name)),
            files: SourceMap::new(),
        }
    }

    pub(crate) fn package(&mut self, folder: &str) -> PackageIndex {
        self.builder.package(Path::new(folder))
    }

    pub(crate) fn file(&mut self, path: &str) -> FileId {
        self.files.insert(path)
    }

    pub(crate) fn define(
        &mut self,
        kind: DefKind,
        name: &str,
        package: PackageIndex,
        file: FileId,
        visibility: Visibility,
    ) -> DefId {
        let new = new_definition(kind, name, package, file, visibility);
        self.builder.define(new.into_item().expect("an item kind"))
    }

    pub(crate) fn member(
        &mut self,
        parent: DefId,
        kind: DefKind,
        name: &str,
        package: PackageIndex,
        file: FileId,
    ) -> DefId {
        let new = new_definition(kind, name, package, file, Visibility::Pub);
        self.builder
            .define_member(parent, new.into_member().expect("a member kind"))
    }

    /// A method or cast whose receiver is no type of its own package, written as `text`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn unattached(
        &mut self,
        receiver: TypeNode,
        text: &str,
        kind: DefKind,
        name: &str,
        package: PackageIndex,
        file: FileId,
        visibility: Visibility,
    ) -> DefId {
        self.builder.define_unattached_member(
            SharedStr::new(text),
            receiver,
            new_definition(kind, name, package, file, visibility)
                .into_member()
                .expect("a member kind"),
        )
    }

    /// `type name := target` (or `distinct`) in `package`.
    pub(crate) fn alias(
        &mut self,
        name: &str,
        target: TypeNode,
        distinct: bool,
        package: PackageIndex,
        file: FileId,
        visibility: Visibility,
    ) -> DefId {
        let new = new_definition(DefKind::TypeAlias, name, package, file, visibility);
        self.builder
            .define_alias(new.with_kind(()), target, distinct)
    }

    pub(crate) fn import(&mut self, package: PackageIndex, file: FileId, import: Import) {
        self.builder.add_import(package, file, import);
    }

    pub(crate) fn viewer(&self, package: PackageIndex, file: FileId) -> Viewer {
        Viewer {
            krate: self.krate,
            package,
            file,
        }
    }

    pub(crate) fn finish(self) -> DefMap {
        let (map, faults) = self.builder.finish();
        assert!(faults.is_empty(), "{faults:?}");
        map
    }
}

fn new_definition(
    kind: DefKind,
    name: &str,
    package: PackageIndex,
    file: FileId,
    visibility: Visibility,
) -> NewDefinition {
    NewDefinition {
        kind,
        name: SharedStr::new(name),
        visibility,
        package,
        file,
        span: line(file, 1),
    }
}

/// The crates a test registers, dependencies first.
pub(crate) fn crates_of(maps: Vec<DefMap>) -> Crates {
    let mut crates = Crates::new();
    for map in maps {
        crates.add(map).expect("distinct crates");
    }
    crates
}

/// The id of the first crate of a test (the one that is compiled).
pub(crate) fn first_crate() -> CrateId {
    AstContext::new().root()
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Root {
    Crate,
    /// `import .net`: from the package of the file.
    Local,
    External(&'static str),
}

fn ident(file: FileId, name: &str, at: usize) -> Ident {
    Ident {
        span: line(file, at),
        str: SharedStr::new(name),
    }
}

fn import_root(file: FileId, root: Root, at: usize) -> ImportRoot {
    match root {
        Root::Crate => ImportRoot::Crate,
        Root::Local => ImportRoot::Local { up: 0 },
        Root::External(name) => ImportRoot::External(ident(file, name, at)),
    }
}

fn import(
    file: FileId,
    at: usize,
    visibility: Visibility,
    root: Root,
    path: &[&str],
    target: ImportTarget,
    alias: Option<&str>,
) -> Import {
    Import {
        attributes: Default::default(),
        visibility,
        root: import_root(file, root, at),
        segments: Arr::from_vec(path.iter().map(|name| ident(file, name, at)).collect()),
        target,
        alias: alias.map(|name| ident(file, name, at)),
        span: line(file, at),
    }
}

/// `import root.path` or `import root.path as alias`: the last name of `path` is the binding.
pub(crate) fn import_path(
    file: FileId,
    at: usize,
    visibility: Visibility,
    root: Root,
    path: &[&str],
    alias: Option<&str>,
) -> Import {
    let name = ident(file, path.last().expect("a name"), at);
    import(
        file,
        at,
        visibility,
        root,
        path,
        ImportTarget::Package { name },
        alias,
    )
}

/// `import root.path.{name, other as alias}`
pub(crate) fn import_items(
    file: FileId,
    at: usize,
    visibility: Visibility,
    root: Root,
    path: &[&str],
    items: &[(&str, Option<&str>)],
) -> Import {
    let items = items
        .iter()
        .map(|(name, alias)| ImportItem {
            name: ident(file, name, at),
            alias: alias.map(|alias| ident(file, alias, at)),
        })
        .collect();
    let target = ImportTarget::Items {
        items: Arr::from_vec(items),
        this: false,
    };
    import(file, at, visibility, root, path, target, None)
}

/// `import root.path.*`
pub(crate) fn import_glob(
    file: FileId,
    at: usize,
    visibility: Visibility,
    root: Root,
    path: &[&str],
) -> Import {
    import(file, at, visibility, root, path, ImportTarget::Glob, None)
}

/// A name looked up from `from`, the way a use in that file would.
pub(crate) fn look_up(
    crates: &Crates,
    from: &Viewer,
    slot: crate::Slot,
    name: &str,
) -> Result<Option<crate::Res>, crate::ResolveFault> {
    crate::Resolver::new(crates).lookup_name(from, slot, &SharedStr::new(name), line(from.file, 99))
}

/// The app crate most tests share: a root package with two files, `shapes` with two, `work/queue`, and `net`.
pub(crate) struct Standard {
    pub(crate) krate: CrateId,
    pub(crate) root: PackageIndex,
    pub(crate) shapes: PackageIndex,
    pub(crate) queue: PackageIndex,
    pub(crate) net: PackageIndex,
    pub(crate) main: FileId,
    pub(crate) other: FileId,
    pub(crate) a: FileId,
    pub(crate) b: FileId,
    pub(crate) n: FileId,
    pub(crate) area: DefId,
    pub(crate) hidden: DefId,
    pub(crate) point_type: DefId,
    pub(crate) point_function: DefId,
    pub(crate) circle: DefId,
    pub(crate) push: DefId,
    pub(crate) connect: DefId,
}

impl Standard {
    pub(crate) fn viewer_main(&self) -> Viewer {
        Viewer {
            krate: self.krate,
            package: self.root,
            file: self.main,
        }
    }

    pub(crate) fn viewer_other(&self) -> Viewer {
        Viewer {
            krate: self.krate,
            package: self.root,
            file: self.other,
        }
    }

    pub(crate) fn viewer_a(&self) -> Viewer {
        Viewer {
            krate: self.krate,
            package: self.shapes,
            file: self.a,
        }
    }
}

/// The standard app crate. `more` adds imports and definitions before the crate is finished; what it returns comes
/// back next to the [`Crates`]. Extra crates (dependencies) are `before`, the app is registered last.
pub(crate) fn standard_with<T>(
    before: Vec<DefMap>,
    more: impl FnOnce(&mut Lab, &Standard) -> T,
) -> (Crates, Standard, T) {
    use Visibility::{Private, Pub};

    let mut lab = Lab::new(first_crate(), "app");
    let root = lab.package("src");
    let shapes = lab.package("src/shapes");
    lab.package("src/work");
    let queue = lab.package("src/work/queue");
    let net = lab.package("src/net");
    let main = lab.file("src/main.sol");
    let other = lab.file("src/other.sol");
    let a = lab.file("src/shapes/a.sol");
    let b = lab.file("src/shapes/b.sol");
    let q = lab.file("src/work/queue/q.sol");
    let n = lab.file("src/net/n.sol");

    let area = lab.define(DefKind::Function, "area", shapes, a, Pub);
    let hidden = lab.define(DefKind::Function, "hidden", shapes, a, Private);
    let shape = lab.define(DefKind::Enum, "Shape", shapes, a, Pub);
    let circle = lab.member(shape, DefKind::Variant, "Circle", shapes, a);
    let point_type = lab.define(DefKind::Struct, "Point", shapes, b, Pub);
    let point_function = lab.define(DefKind::Function, "Point", shapes, b, Pub);
    let push = lab.define(DefKind::Function, "push", queue, q, Pub);
    let connect = lab.define(DefKind::Function, "connect", net, n, Pub);

    let standard = Standard {
        krate: lab.krate,
        root,
        shapes,
        queue,
        net,
        main,
        other,
        a,
        b,
        n,
        area,
        hidden,
        point_type,
        point_function,
        circle,
        push,
        connect,
    };
    let extra = more(&mut lab, &standard);

    let mut maps = before;
    maps.push(lab.finish());
    (crates_of(maps), standard, extra)
}

pub(crate) fn standard(more: impl FnOnce(&mut Lab, &Standard)) -> (Crates, Standard) {
    let (crates, standard, ()) = standard_with(vec![], more);
    (crates, standard)
}
