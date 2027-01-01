//! The embedded crate `std`: loaded into the compiler before the crate that is compiled, so that its prelude is in
//! the scope of every file.

use std::path::Path;

use ::resolve::{Res, Resolver, Slot};
use collect::Viewer;
use utils::{
    collections::shared_str::SharedStr,
    span::{Span, SpanLine},
};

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
    // moves and borrows too, which a compile of another crate does not check again
    let mut compiler = Compiler::new(Mode::Normal).with_standard_checked();

    compiler.load_standard().expect("loads");

    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
    assert!(
        compiler.counts().borrowck_visits > 0,
        "std was borrow checked"
    );
}

#[test]
fn std_is_not_checked_for_moves_and_borrows_again_unless_asked() {
    let mut compiler = Compiler::new(Mode::Normal);

    compiler.load_standard().expect("loads");

    assert_eq!(compiler.counts().borrowck_visits, 0);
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
        .lookup_name(&viewer, Slot::Value, &SharedStr::new("max"), span)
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
    for package in [
        "cmp",
        "collections",
        "env",
        "error",
        "fmt",
        "fs",
        "http",
        "io",
        "iter",
        "json",
        "marker",
        "mem",
        "option",
        "panic",
        "str",
        "time",
    ] {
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
        "import (\n std.env\n std.fs.File\n std.http.{Server, Request, Response}\n std.io.IoError\n std.json\n std.time.SystemTime\n)\npub main() {}",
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
            .lookup_name(&viewer, Slot::Type, &SharedStr::new(name), span)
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

/// A file under `standard/` that the list `build.rs` writes misses would be silently left out of `std`.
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

/// Compiles `source` next to `std` and expects no fault, apart from what typeck cannot type yet.
fn assert_compiles_with_std(source: &str) {
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("loads");

    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("registers");

    let faults: Vec<_> = compiler
        .faults()
        .iter()
        .filter(|fault| !super::is_not_yet_supported(fault))
        .collect();
    assert!(faults.is_empty(), "{faults:?}");
}

/// docs/PRELUDE.md 1: the types every file sees.
#[test]
fn the_prelude_has_its_types() {
    assert_compiles_with_std(
        "struct S&(\n    a str,\n    b &str,\n    c StringBuilder,\n    d Option<int>,\n    e Res<int, str>,\n    f Map<str, int>,\n    g Formatter&,\n)",
    );
}

/// docs/PRELUDE.md 2: the traits a sample implements or bounds with.
#[test]
fn the_prelude_has_its_traits() {
    assert_compiles_with_std(
        "f<T: Clone + AutoClone + Debug + Display + PartialEq + Eq + PartialOrd + Ord + Hash>(x T) {}\nh<E: Error>(e E) {}\ng<I: Iterator<Item = int> + IntoIterator + Len>(i I) {}",
    );
}

/// docs/PRELUDE.md 3: the functions.
#[test]
fn the_prelude_has_its_functions() {
    assert_compiles_with_std(
        "f(x int) {\n    print(\"a\")\n    println(\"b\")\n    eprintln(\"c\")\n    assert(x > 0)\n    assertEq(x, 1)\n    assertNe(x, 2)\n    debugAssert(x > 0)\n    boxed := new(x)\n    if x > 1 { panic(\"no\") }\n    todo()\n    todo(\"later\")\n    unreachable()\n}",
    );
}

/// The HIR of `std`, printed.
fn standard_printout() -> String {
    let mut compiler = Compiler::new(Mode::Normal);
    let standard = compiler.load_standard().expect("loads");
    let map = compiler.crates().get(standard).expect("registered");
    let data = compiler.crate_data(standard).expect("data");
    hir::visualize::hir_to_code(data.hir(), map)
}

#[test]
fn a_user_type_can_be_a_sink_and_fail_with_a_format_error() {
    assert_compiles_with_std(
        "struct Full(used uint)\nFull::impl Sink {\n    write(&mut this, text &str) Res<none, FmtError> => Err(FmtError.())\n}",
    );
}

#[test]
fn formatting_goes_through_one_formatter_over_a_sink() {
    let text = standard_printout();

    for part in [
        "type FmtError := distinct none",
        "struct Formatter&(sink &mut dyn Sink, spec FormatSpec)",
        "write(&mut this, text &str) FmtRes",
        "writeChar(&mut this, ch char) FmtRes",
        "fmt(&this, f &mut Formatter&) FmtRes",
        "debug(&this, f &mut Formatter&) FmtRes",
        "displayStr(&this) str",
        "StringBuilder::impl Sink",
    ] {
        assert!(text.contains(part), "missing `{part}` in:\n{text}");
    }
}

#[test]
fn a_file_is_a_sink_that_reports_on_close() {
    let text = standard_printout();

    for part in [
        "File::impl Sink",
        "File::print(&mut this, value impl Display) Res<none, IoError>",
        "File::close(this) Res<none, IoError>",
    ] {
        assert!(text.contains(part), "missing `{part}` in:\n{text}");
    }
}

/// Every name of the prelude is defined in an ordinary package of `std` and re-exported by `std.prelude`, so it
/// is in the scope of every file and has a path to import it by.
#[test]
fn a_prelude_name_is_the_re_export_of_a_std_package() {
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
    let standard = compiler.crates().by_name("std").expect("std");

    let types: &[(&str, &[&str])] = &[
        ("cmp", &["PartialEq", "Eq", "PartialOrd", "Ord", "Hash"]),
        (
            "fmt",
            &["Formatter", "FmtError", "Sink", "Display", "Debug"],
        ),
        ("str", &["str", "StringBuilder"]),
        ("option", &["Option"]),
        ("error", &["Res", "Error"]),
        ("iter", &["Iterator", "IntoIterator", "Len"]),
        ("collections", &["Map"]),
        ("marker", &["Clone", "AutoClone"]),
    ];
    let values: &[(&str, &[&str])] = &[
        ("cmp", &["min", "max"]),
        ("io", &["print", "println", "eprintln"]),
        (
            "panic",
            &[
                "panic",
                "unreachable",
                "assert",
                "assertEq",
                "debugAssert",
                "todo",
            ],
        ),
        ("mem", &["new"]),
    ];

    for (slot, table) in [(Slot::Type, types), (Slot::Value, values)] {
        for (home, names) in table {
            for name in *names {
                let found = Resolver::new(compiler.crates())
                    .lookup_name(&viewer, slot, &SharedStr::new(name), span)
                    .expect("no fault");
                let Some(Res::Definition(id)) = found else {
                    panic!("{name} is not found: {found:?}");
                };
                let path = standard.path(id).expect("a std definition").to_string();
                assert_eq!(path, format!("std.{home}.{name}"), "{name}");
            }
        }
    }
}

// a method `std` gives a type through a trait is one of its methods too: yours is used instead
#[test]
fn a_method_with_the_name_of_one_of_a_std_impl_shadows_it() {
    let names = |source: &str| {
        let mut file_system = MemoryFileSystem::new();
        file_system.file(super::root_file(source), source);
        let mut compiler = Compiler::new(Mode::Normal);
        compiler.load_standard().expect("std");
        compiler
            .compile_crate_with("app", "<crate>", &file_system)
            .expect("compiled");
        compiler
            .faults()
            .iter()
            .map(CompileFault::name)
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names("int::eq(&this) bool => true"),
        ["ShadowsStandardMethod"]
    );
    assert_eq!(
        names("str::len(&this) uint => 0"),
        ["ShadowsStandardMethod"]
    );
    assert_eq!(names("int::other(&this) bool => true"), [""; 0]);
}

/// An error in a line that does not parse takes the other faults of its item with it, after they were counted.
#[test]
fn a_std_with_a_line_that_does_not_parse_is_reported_and_not_a_panic() {
    let mut file_system = crate::MemoryFileSystem::new();
    file_system.file(
        "std/src/lib.sol",
        "f() {\n    a := nope\n    b := alsoNope\n    c := )\n}",
    );
    let mut compiler = Compiler::new(Mode::Normal);
    compiler
        .compile_in(
            crate::standard::STANDARD_NAME,
            std::path::Path::new("std"),
            &file_system,
        )
        .expect("compiles");
    assert!(compiler.error_count() > 0);
}

/// What `sol` shows when `main` cannot be built, with `broken` as one more file of `std`.
fn shown_of_std(broken: &str, main: &str) -> Vec<crate::CompileFault> {
    let mut files = crate::standard::standard_file_system();
    files.file("<std>/src/collections/broken.sol", broken);
    let mut user = MemoryFileSystem::new();
    user.file("app/src/main.sol", main);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler
        .compile_in(
            crate::standard::STANDARD_NAME,
            std::path::Path::new(crate::standard::STANDARD_FOLDER),
            &files,
        )
        .expect("std compiles");
    let krate = compiler
        .compile_crate_with("app", "app", &user)
        .expect("compiles");
    let checked = compiler.faults_of_standard_in(krate, &files);
    checked.faults().to_vec()
}

const UNBUILT: &str = "pub brokenCalled() int {\n    pair := (a: 1)\n    1\n}\npub brokenUncalled() {\n    pair := (a: 1)\n}";

#[test]
fn an_unbuilt_std_function_that_is_called_says_why() {
    let faults = shown_of_std(
        UNBUILT,
        "import std.collections.brokenCalled\npub main() {\n    println(brokenCalled())\n}",
    );

    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(matches!(faults[0], crate::CompileFault::Type(_)));
}

#[test]
fn an_unbuilt_std_function_that_is_not_called_is_not_shown() {
    let faults = shown_of_std(UNBUILT, "pub main() {}");

    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_move_fault_of_std_is_shown() {
    let faults = shown_of_std(
        "pub(crate) brokenTake(all [dyn]int) {\n    first := all\n    second := all\n}",
        "pub main() {}",
    );

    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(matches!(faults[0], crate::CompileFault::Move(_)));
}

#[test]
fn an_unbuilt_std_function_that_a_test_calls_says_why() {
    let mut files = crate::standard::standard_file_system();
    files.file("<std>/src/collections/broken.sol", UNBUILT);
    let mut user = MemoryFileSystem::new();
    user.file(
        "app/src/main.sol",
        "import std.collections.brokenCalled\n#[test]\ncalls() {\n    println(brokenCalled())\n}\npub main() {}",
    );
    let mut compiler = Compiler::new(Mode::Test);
    compiler
        .compile_in(
            crate::standard::STANDARD_NAME,
            std::path::Path::new(crate::standard::STANDARD_FOLDER),
            &files,
        )
        .expect("std compiles");
    let krate = compiler
        .compile_crate_with("app", "app", &user)
        .expect("compiles");
    let tests = compiler.tests(krate);

    let run = compiler
        .run_test(krate, &tests[0], &mut Vec::new(), &mut Vec::new())
        .expect("runs");

    let checked = compiler.faults_behind_test_in(&run, &files);
    assert_eq!(checked.faults().len(), 1, "{:?}", checked.faults());
}
