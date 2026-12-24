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
    assert!(krate.files().len() >= 2);
    assert_eq!(
        compiler.ast_context().root_crate().files().len(),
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
    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("registers");
    let package = compiler
        .crates()
        .get(krate)
        .and_then(|map| map.root_package())
        .expect("root");
    let file = compiler.crate_data(krate).expect("data").parsed().files()[0].id();
    let viewer = Viewer {
        krate,
        package,
        file,
    };

    let span = Span::new_line(viewer.file, SpanLine { line: 0, offset: 0 });
    let found = Resolver::new(compiler.crates())
        .lookup_name(&viewer, Slot::Value, "max", span)
        .expect("no fault");

    let Some(Res::Definition(id)) = found else {
        panic!("max is not found: {found:?}");
    };
    let standard = compiler.crates().by_name("std").expect("std");
    assert_eq!(id.krate(), standard.krate());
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
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("registers");

    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
}

#[test]
fn the_comparison_traits_are_in_the_prelude() {
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("loads");

    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/main.sol", "main() {}");
    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("registers");
    let package = compiler
        .crates()
        .get(krate)
        .and_then(|map| map.root_package())
        .expect("root");
    let file = compiler.crate_data(krate).expect("data").parsed().files()[0].id();
    let viewer = Viewer {
        krate,
        package,
        file,
    };

    let span = Span::new_line(viewer.file, SpanLine { line: 0, offset: 0 });
    for name in ["PartialEq", "PartialOrd"] {
        let found = Resolver::new(compiler.crates())
            .lookup_name(&viewer, Slot::Type, name, span)
            .expect("no fault");

        let Some(Res::Definition(id)) = found else {
            panic!("{name} is not found: {found:?}");
        };
        let standard = compiler.crates().by_name("std").expect("std");
        assert_eq!(id.krate(), standard.krate());
    }
}

#[test]
fn a_file_id_names_one_file_in_std_and_in_the_crate_that_is_compiled() {
    // review AR1: ids used to be per crate, so a fault of `std` pointed at a file of the user crate
    let mut compiler = Compiler::new(Mode::Normal);
    let standard = compiler.load_standard().expect("loads");

    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/main.sol", "main() {}");
    let parsed = compiler.parse_only(Path::new("<crate>"), &file_system);

    let context = compiler.ast_context();
    let std_files = &context.get_crate(standard).expect("std").files();
    let own_files: Vec<_> = parsed.files.iter().map(|file| file.id).collect();
    assert!(!std_files.is_empty() && !own_files.is_empty());
    for id in &own_files {
        assert!(!std_files.contains(id), "{id:?} is a file of both crates");
    }

    let path_of = |id| context.sources().get(id).expect("registered").to_owned();
    assert!(
        path_of(std_files[0]).ends_with("src/lib.sol") || path_of(std_files[0]).ends_with(".sol")
    );
    assert!(path_of(own_files[0]).ends_with("src/main.sol"));
    assert!(!path_of(std_files[0]).ends_with("src/main.sol"));
}

#[test]
fn std_is_checked_like_any_other_crate_when_it_is_loaded() {
    // review K2: `std` used to be parsed and collected only, so its import and member faults were never looked for
    let mut compiler = Compiler::new(Mode::Normal);

    let standard = compiler.load_standard().expect("loads");

    assert!(compiler.attached(standard).is_some());
    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
}

#[test]
fn a_resolved_crate_keeps_what_it_attached_in_the_compiler() {
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("loads");

    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/main.sol", "main() {}");
    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("registers");

    assert!(compiler.attached(krate).is_some());
    assert!(compiler.crate_data(krate).is_some());
}

#[test]
fn std_loaded_twice_is_a_fault_and_the_first_one_stays() {
    let mut compiler = Compiler::new(Mode::Normal);
    let first = compiler.load_standard().expect("loads");

    assert!(compiler.load_standard().is_err());
    assert_eq!(
        compiler.crates().by_name("std").map(|map| map.krate()),
        Some(first)
    );
}

/// A new file under `standard/` that is not in the list of `standard.rs` would be silently left out of `std`.
#[test]
fn the_embedded_list_of_std_files_is_the_folder() {
    fn walk(folder: &std::path::Path, base: &std::path::Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(folder).expect("readable folder") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(&path, base, found);
            } else if path
                .extension()
                .is_some_and(|ext| ext == "sol" || ext == "gol")
            {
                let relative = path.strip_prefix(base).expect("inside the base");
                found.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("standard");
    let mut on_disk = vec![];
    walk(&base, &base, &mut on_disk);
    on_disk.sort();

    let mut listed: Vec<String> = crate::standard::file_paths()
        .into_iter()
        .map(String::from)
        .collect();
    listed.sort();
    assert_eq!(listed, on_disk);
}
