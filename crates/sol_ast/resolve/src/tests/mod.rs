mod attach;
mod attached_paths;
mod check;
mod crates;
mod explicit;
mod globs;
mod lab;
mod name_paths;
mod path;
mod prelude;
mod reexports;
mod resolutions;
mod shadowing;
mod visualize;

use ast::{AstContext, Crate, CrateId, Visibility};
use collect::{DefId, DefMapBuilder, ItemKind, MemberKind, NewDefinition, PackageIndex, Viewer};
use utils::span::SourceMap;
use utils::{
    collections::shared_str::SharedStr,
    span::{FileId, Span, SpanLine},
};

use crate::{Crates, PathRoot, PathSegment, RawPath};

/// Two crates, `app` and `std`, with the packages and items the path tests walk.
pub(crate) struct World {
    pub(crate) crates: Crates,
    pub(crate) app: CrateId,
    pub(crate) std: CrateId,
    pub(crate) app_root: PackageIndex,
    pub(crate) shapes: PackageIndex,
    pub(crate) deep: PackageIndex,
    pub(crate) main_file: FileId,
    pub(crate) shapes_a: FileId,
    pub(crate) shapes_b: FileId,
    pub(crate) area: DefId,
    pub(crate) hidden: DefId,
    pub(crate) internal: DefId,
    pub(crate) shape: DefId,
    pub(crate) circle: DefId,
    pub(crate) describe: DefId,
    pub(crate) vec2: DefId,
    pub(crate) point_type: DefId,
    pub(crate) point_function: DefId,
    pub(crate) config_new: DefId,
    pub(crate) connect: DefId,
    pub(crate) test_helper: DefId,
    pub(crate) max: DefId,
}

impl World {
    pub(crate) fn new() -> Self {
        let app = AstContext::new().root();
        let std = another_crate();

        let mut files = SourceMap::new();
        let main_file = files.insert("src/main.sol");
        let shapes_a = files.insert("src/shapes/a.sol");
        let shapes_b = files.insert("src/shapes/b.sol");
        let net_file = files.insert("src/net/tcp.sol");
        let tests_file = files.insert("tests/t.sol");

        let mut builder = DefMapBuilder::new(app, SharedStr::new("app"));
        let app_root = builder.package("src".as_ref());
        let shapes = builder.package("src/shapes".as_ref());
        let deep = builder.package("src/shapes/deep".as_ref());
        let net = builder.package("src/net".as_ref());
        let tests = builder.package("tests".as_ref());

        let area = builder.define(item(
            ItemKind::Function,
            "area",
            shapes,
            shapes_a,
            Visibility::Pub,
        ));
        let hidden = builder.define(item(
            ItemKind::Function,
            "hidden",
            shapes,
            shapes_a,
            Visibility::Private,
        ));
        let internal = builder.define(item(
            ItemKind::Function,
            "internal",
            shapes,
            shapes_a,
            Visibility::PubThis,
        ));

        let shape = builder.define(item(
            ItemKind::Enum,
            "Shape",
            shapes,
            shapes_a,
            Visibility::Pub,
        ));
        let circle = builder.define_member(
            shape,
            item(
                MemberKind::Variant,
                "Circle",
                shapes,
                shapes_a,
                Visibility::Pub,
            ),
        );
        builder.define_member(
            shape,
            item(
                MemberKind::Variant,
                "Square",
                shapes,
                shapes_a,
                Visibility::Pub,
            ),
        );
        let describe = builder.define_member(
            shape,
            item(
                MemberKind::Method,
                "describe",
                shapes,
                shapes_a,
                Visibility::Pub,
            ),
        );

        let vec2 = builder.define(item(
            ItemKind::Struct,
            "Vec2",
            shapes,
            shapes_b,
            Visibility::Pub,
        ));
        builder.define_member(
            vec2,
            item(MemberKind::Field, "size", shapes, shapes_b, Visibility::Pub),
        );

        let point_type = builder.define(item(
            ItemKind::Struct,
            "Point",
            shapes,
            shapes_b,
            Visibility::Pub,
        ));
        let point_function = builder.define(item(
            ItemKind::Function,
            "Point",
            shapes,
            shapes_b,
            Visibility::Pub,
        ));

        let config = builder.define(item(
            ItemKind::Struct,
            "Config",
            shapes,
            shapes_b,
            Visibility::Pub,
        ));
        let config_new = builder.define_member(
            config,
            item(MemberKind::Method, "new", shapes, shapes_b, Visibility::Pub),
        );

        let connect = builder.define(item(
            ItemKind::Function,
            "connect",
            net,
            net_file,
            Visibility::Pub,
        ));
        let test_helper = builder.define(item(
            ItemKind::Function,
            "helper",
            tests,
            tests_file,
            Visibility::Pub,
        ));
        let (app_map, faults) = builder.finish();
        assert!(faults.is_empty(), "{faults:?}");

        let std_file = files.insert("src/prelude/prelude.sol");
        let mut builder = DefMapBuilder::new(std, SharedStr::new("std"));
        builder.package("src".as_ref());
        let prelude = builder.package("src/prelude".as_ref());
        let max = builder.define(item(
            ItemKind::Function,
            "max",
            prelude,
            std_file,
            Visibility::Pub,
        ));
        builder.define(item(
            ItemKind::Function,
            "internal",
            prelude,
            std_file,
            Visibility::PubCrate,
        ));
        let (std_map, faults) = builder.finish();
        assert!(faults.is_empty(), "{faults:?}");

        let mut crates = Crates::new();
        crates.add(std_map).expect("std");
        crates.add(app_map).expect("app");

        Self {
            crates,
            app,
            std,
            app_root,
            shapes,
            deep,
            main_file,
            shapes_a,
            shapes_b,
            area,
            hidden,
            internal,
            shape,
            circle,
            describe,
            vec2,
            point_type,
            point_function,
            config_new,
            connect,
            test_helper,
            max,
        }
    }

    pub(crate) fn viewer_main(&self) -> Viewer {
        Viewer {
            krate: self.app,
            package: self.app_root,
            file: self.main_file,
        }
    }

    pub(crate) fn viewer_shapes_a(&self) -> Viewer {
        Viewer {
            krate: self.app,
            package: self.shapes,
            file: self.shapes_a,
        }
    }

    pub(crate) fn viewer_shapes_b(&self) -> Viewer {
        Viewer {
            krate: self.app,
            package: self.shapes,
            file: self.shapes_b,
        }
    }
}

fn item<K>(
    kind: K,
    name: &str,
    package: PackageIndex,
    file: FileId,
    visibility: Visibility,
) -> NewDefinition<K> {
    NewDefinition {
        kind,
        name: SharedStr::new(name),
        visibility,
        package,
        file,
        span: line(file, 1),
    }
}

/// A crate id that differs from the one of [`GlobalContext::new`]`().root()`.
pub(crate) fn another_crate() -> CrateId {
    AstContext::new().add_crate(Crate::new)
}

/// An id that is neither the root nor the first added crate of a context: the world has used those two.
pub(crate) fn a_third_crate() -> CrateId {
    let mut context = AstContext::new();
    context.add_crate(Crate::new);
    context.add_crate(Crate::new)
}

pub(crate) fn line(file: FileId, number: usize) -> Span {
    Span::new_line(
        file,
        SpanLine {
            line: number,
            offset: 0,
        },
    )
}

/// A path written in `file`, one segment per line so that a fault can name the segment it is about.
pub(crate) fn raw_path(file: FileId, root: PathRoot, names: &[&str]) -> RawPath {
    let segments = names
        .iter()
        .enumerate()
        .map(|(position, name)| PathSegment {
            name: SharedStr::new(name),
            span: line(file, position + 1),
        })
        .collect();
    RawPath {
        root,
        span: line(file, 1),
        segments,
    }
}
