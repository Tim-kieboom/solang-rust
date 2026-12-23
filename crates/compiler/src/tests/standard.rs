//! The embedded crate `std`: loaded into the compiler before the crate that is compiled, so that its prelude is in
//! the scope of every file.

use std::path::Path;

use ::resolve::{Res, Resolver, Slot};
use collect::Viewer;
use utils::span::{Span, SpanLine};

use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

#[test]
fn std_is_loaded_as_the_crate_std() {
    let mut compiler = Compiler::new(Mode::Normal);

    let standard = compiler.load_standard().expect("loads");

    let map = compiler.crates().by_name("std").expect("registered");
    assert_eq!(map.krate(), standard);
    assert!(
        map.root_package()
            .and_then(|root| map.child_package(root, "prelude"))
            .is_some(),
        "std has the package std.prelude"
    );
}

#[test]
fn the_embedded_source_of_std_is_free_of_faults() {
    let mut compiler = Compiler::new(Mode::Normal);

    compiler.load_standard().expect("loads");

    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
}

#[test]
fn std_is_a_crate_of_its_own() {
    let mut compiler = Compiler::new(Mode::Normal);

    let standard = compiler.load_standard().expect("loads");

    assert_ne!(standard, compiler.ast_context().root());
}

#[test]
fn the_files_of_std_are_known_to_the_crate_of_std() {
    let mut compiler = Compiler::new(Mode::Normal);

    let standard = compiler.load_standard().expect("loads");

    let krate = compiler.ast_context().get_crate(standard).expect("crate");
    assert!(krate.files.iter().count() >= 2);
    assert_eq!(
        compiler.ast_context().root_crate().files.iter().count(),
        0,
        "the crate that is compiled does not get them"
    );
}

#[test]
fn std_is_loaded_once() {
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("loads");

    let second = compiler.load_standard();

    assert!(matches!(second, Err(CompileFault::Resolve(_))));
}

#[test]
fn a_name_of_the_prelude_is_in_the_scope_of_the_crate_that_is_compiled() {
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("loads");

    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/main.sol", "main() {}");
    let parsed = compiler.parse_with(Path::new("<crate>"), &file_system);
    let map = compiler.collect(&parsed, "app");
    let viewer = Viewer {
        krate: map.krate(),
        package: map.root_package().expect("root"),
        file: parsed.files[0].id,
    };
    let root = compiler.ast_context().root();
    compiler.resolve(map, root).expect("registers");

    let span = Span::new_line(viewer.file, SpanLine { line: 0, offset: 0 });
    let found = Resolver::new(compiler.crates())
        .lookup_name(&viewer, Slot::Value, "max", span)
        .expect("no fault");

    let Some(Res::Definition(id)) = found else {
        panic!("max is not found: {found:?}");
    };
    let standard = compiler.crates().by_name("std").expect("std");
    assert_eq!(id.krate, standard.krate());
}

#[test]
fn std_has_the_packages_the_samples_import() {
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("loads");

    let map = compiler.crates().by_name("std").expect("std");
    let root = map.root_package().expect("root");
    for package in ["cmp", "env", "fs", "http", "io", "json", "time"] {
        assert!(
            map.child_package(root, package).is_some(),
            "std.{package} is missing"
        );
    }
}

#[test]
fn imports_of_the_std_stubs_resolve() {
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("loads");

    let mut file_system = MemoryFileSystem::new();
    file_system.file(
        "<crate>/src/main.sol",
        "import (\n std.env\n std.fs.File\n std.http.{Server, Request, Response}\n std.io.IoError\n std.json\n std.time.SystemTime\n)\nmain() {}",
    );
    let parsed = compiler.parse_with(Path::new("<crate>"), &file_system);
    let map = compiler.collect(&parsed, "app");
    let root = compiler.ast_context().root();
    compiler.resolve(map, root).expect("registers");

    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
}

#[test]
fn the_comparison_traits_are_in_the_prelude() {
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("loads");

    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/main.sol", "main() {}");
    let parsed = compiler.parse_with(Path::new("<crate>"), &file_system);
    let map = compiler.collect(&parsed, "app");
    let viewer = Viewer {
        krate: map.krate(),
        package: map.root_package().expect("root"),
        file: parsed.files[0].id,
    };
    let root = compiler.ast_context().root();
    compiler.resolve(map, root).expect("registers");

    let span = Span::new_line(viewer.file, SpanLine { line: 0, offset: 0 });
    for name in ["PartialEq", "PartialOrd"] {
        let found = Resolver::new(compiler.crates())
            .lookup_name(&viewer, Slot::Type, name, span)
            .expect("no fault");

        let Some(Res::Definition(id)) = found else {
            panic!("{name} is not found: {found:?}");
        };
        let standard = compiler.crates().by_name("std").expect("std");
        assert_eq!(id.krate, standard.krate());
    }
}
