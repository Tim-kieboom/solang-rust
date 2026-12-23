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
use collect::{DefId, DefKind, DefMapBuilder, NewDefinition, PackageIndex, Viewer};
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
    pub(crate) circle_method: DefId,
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

        let mut app_files = Crate::new(app);
        let main_file = app_files.insert_file("src/main.sol");
        let shapes_a = app_files.insert_file("src/shapes/a.sol");
        let shapes_b = app_files.insert_file("src/shapes/b.sol");
        let net_file = app_files.insert_file("src/net/tcp.sol");
        let tests_file = app_files.insert_file("tests/t.sol");

        let mut builder = DefMapBuilder::new(app, SharedStr::new("app"));
        let app_root = builder.package("src".as_ref());
        let shapes = builder.package("src/shapes".as_ref());
        let deep = builder.package("src/shapes/deep".as_ref());
        let net = builder.package("src/net".as_ref());
        let tests = builder.package("tests".as_ref());

        let area = builder.define(item(
            DefKind::Function,
            "area",
            shapes,
            shapes_a,
            Visibility::Pub,
        ));
        let hidden = builder.define(item(
            DefKind::Function,
            "hidden",
            shapes,
            shapes_a,
            Visibility::Private,
        ));
        let internal = builder.define(item(
            DefKind::Function,
            "internal",
            shapes,
            shapes_a,
            Visibility::PubThis,
        ));

        let shape = builder.define(item(
            DefKind::Enum,
            "Shape",
            shapes,
            shapes_a,
            Visibility::Pub,
        ));
        // the method comes first: only the rule "a variant wins" can then pick the variant
        let circle_method = builder.define_member(
            shape,
            item(DefKind::Method, "Circle", shapes, shapes_a, Visibility::Pub),
        );
        let circle = builder.define_member(
            shape,
            item(
                DefKind::Variant,
                "Circle",
                shapes,
                shapes_a,
                Visibility::Pub,
            ),
        );
        builder.define_member(
            shape,
            item(
                DefKind::Variant,
                "Square",
                shapes,
                shapes_a,
                Visibility::Pub,
            ),
        );
        let describe = builder.define_member(
            shape,
            item(
                DefKind::Method,
                "describe",
                shapes,
                shapes_a,
                Visibility::Pub,
            ),
        );

        let vec2 = builder.define(item(
            DefKind::Struct,
            "Vec2",
            shapes,
            shapes_b,
            Visibility::Pub,
        ));
        builder.define_member(
            vec2,
            item(DefKind::Field, "size", shapes, shapes_b, Visibility::Pub),
        );

        let point_type = builder.define(item(
            DefKind::Struct,
            "Point",
            shapes,
            shapes_b,
            Visibility::Pub,
        ));
        let point_function = builder.define(item(
            DefKind::Function,
            "Point",
            shapes,
            shapes_b,
            Visibility::Pub,
        ));

        let config = builder.define(item(
            DefKind::Struct,
            "Config",
            shapes,
            shapes_b,
            Visibility::Pub,
        ));
        let config_new = builder.define_member(
            config,
            item(DefKind::Method, "new", shapes, shapes_b, Visibility::Pub),
        );

        let connect = builder.define(item(
            DefKind::Function,
            "connect",
            net,
            net_file,
            Visibility::Pub,
        ));
        let test_helper = builder.define(item(
            DefKind::Function,
            "helper",
            tests,
            tests_file,
            Visibility::Pub,
        ));
        let (app_map, faults) = builder.finish();
        assert!(faults.is_empty(), "{faults:?}");

        let mut std_files = Crate::new(std);
        let std_file = std_files.insert_file("src/prelude/prelude.sol");
        let mut builder = DefMapBuilder::new(std, SharedStr::new("std"));
        builder.package("src".as_ref());
        let prelude = builder.package("src/prelude".as_ref());
        let max = builder.define(item(
            DefKind::Function,
            "max",
            prelude,
            std_file,
            Visibility::Pub,
        ));
        builder.define(item(
            DefKind::Function,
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
            circle_method,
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

fn item(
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
