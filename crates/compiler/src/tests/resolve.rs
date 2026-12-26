//! The resolve stage as the driver runs it: parse, collect, then check the imports of the crate.

use std::path::Path;

use ast::{AstContext, CrateId};
use faults::DisplayErrorMode;
use resolve::{ResolveFault, ResolveFaultKind, Resolver};

use crate::{CompileFault, Compiler, Crates, MemoryFileSystem, Mode};

struct Checked {
    faults: Vec<CompileFault>,
    context: AstContext,
}

/// Parses the files as the crate `app` and collects it.
fn load(files: &[(&str, &str)]) -> (Crates, AstContext, CrateId) {
    let mut file_system = MemoryFileSystem::new();
    for (path, text) in files {
        file_system.file(format!("<crate>/{path}"), *text);
    }

    let mut compiler = Compiler::new(Mode::Normal);
    let parsed = compiler.parse_only(Path::new("<crate>"), &file_system);
    let len = compiler.faults().len();

    let krate = parsed.krate();
    let map = compiler
        .collect(&parsed, "app")
        .expect("the crate collects");
    assert!(compiler.faults().len() == len, "{:?}", compiler.faults());

    let mut crates = Crates::new();
    crates.add(map).expect("one crate");
    (crates, compiler.ast_context, krate)
}

/// Parses the files as the crate `app`, collects it and checks its imports.
fn check(files: &[(&str, &str)]) -> Checked {
    let (crates, context, krate) = load(files);
    let faults = Resolver::new(&crates)
        .check_imports(krate)
        .into_iter()
        .map(CompileFault::from)
        .collect();

    Checked { faults, context }
}

/// The same, then attaches the members that no type of their package owns.
fn attach(files: &[(&str, &str)]) -> Checked {
    let (crates, context, krate) = load(files);
    let resolver = Resolver::new(&crates);

    let mut faults = vec![];
    resolver.attach_members(krate, &mut faults);
    Checked { faults, context }
}

fn resolve_faults(checked: &Checked) -> Vec<&ResolveFault> {
    checked
        .faults
        .iter()
        .map(|fault| match fault {
            CompileFault::Resolve(fault) => fault,
            other => panic!("not a resolve fault: {other:?}"),
        })
        .collect()
}

#[test]
fn imports_that_resolve_have_no_faults() {
    let checked = check(&[
        ("src/main.sol", "import crate.net.{connect}\nmain() {}"),
        ("src/net/client.sol", "pub connect() {}"),
    ]);

    assert!(checked.faults.is_empty(), "{:?}", checked.faults);
}

#[test]
fn a_broken_import_is_a_resolve_fault_at_its_line() {
    let checked = check(&[
        ("src/main.sol", "main() {}\nimport crate.nowhere.{thing}\n"),
        ("src/net/client.sol", "pub connect() {}"),
    ]);

    let faults = resolve_faults(&checked);
    assert_eq!(faults.len(), 1, "{:?}", checked.faults);
    assert!(matches!(
        faults[0].kind,
        ResolveFaultKind::UnknownPackage { ref name } if &**name == "nowhere"
    ));
    assert_eq!(faults[0].span.start.line, 2);
}

#[test]
fn a_resolve_fault_has_the_mode_the_span_and_the_message_of_its_stage() {
    let checked = check(&[
        ("src/main.sol", "import crate.net.{missing}\nmain() {}"),
        ("src/net/client.sol", "pub connect() {}"),
    ]);
    let fault = &checked.faults[0];

    assert_eq!(fault.mode(), faults::FaultMode::Error);
    assert_eq!(fault.span().start.line, 1);
    assert!(fault.message().contains("missing"), "{}", fault.message());
    assert_eq!(fault.to_string(), fault.message());
}

#[test]
fn a_resolve_fault_is_shown_with_its_file() {
    let checked = check(&[
        ("src/main.sol", "import crate.net.{missing}\nmain() {}"),
        ("src/net/client.sol", "pub connect() {}"),
    ]);

    let shown = checked.faults[0].display(checked.context.sources(), DisplayErrorMode::NONE);

    assert!(shown.contains("main.sol"), "{shown}");
    assert!(shown.contains("missing"), "{shown}");
}

#[test]
fn a_resolve_fault_converts_into_a_compile_fault() {
    let checked = check(&[
        ("src/main.sol", "import crate.net.{missing}\nmain() {}"),
        ("src/net/client.sol", "pub connect() {}"),
    ]);
    let CompileFault::Resolve(fault) = checked.faults[0].clone() else {
        panic!("a resolve fault");
    };

    let again = CompileFault::from(fault);

    assert!(matches!(again, CompileFault::Resolve(_)));
}

#[test]
fn every_broken_import_is_reported_once_in_source_order() {
    let checked = check(&[
        (
            "src/main.sol",
            "import crate.net.{two}\nimport crate.net.{one}\nmain() {}",
        ),
        ("src/net/client.sol", "pub connect() {}"),
    ]);

    let lines: Vec<_> = checked
        .faults
        .iter()
        .map(|fault| fault.span().start.line)
        .collect();
    assert_eq!(lines, [1, 2]);
}

#[test]
fn an_unknown_crate_is_not_found_in_the_registry() {
    let crates = Crates::new();
    let resolver = Resolver::new(&crates);
    assert!(resolver.check_imports(AstContext::new().root()).is_empty());
}

// ---- members no type of their package owns ----

#[test]
fn a_method_of_an_imported_type_attaches_without_faults() {
    let checked = attach(&[
        (
            "src/main.sol",
            "import crate.shapes.{Point}\nPoint::length(&this) int => 1\nmain() {}",
        ),
        ("src/shapes/point.sol", "pub struct Point(x int)"),
    ]);

    assert!(checked.faults.is_empty(), "{:?}", checked.faults);
}

#[test]
fn a_method_of_a_type_that_is_not_imported_is_an_unresolved_type() {
    let checked = attach(&[
        ("src/main.sol", "Point::length(&this) int => 1\nmain() {}"),
        ("src/shapes/point.sol", "pub struct Point(x int)"),
    ]);

    let faults = resolve_faults(&checked);
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::UnresolvedType { name, .. } if &**name == "Point"
    ));
}

#[test]
fn a_public_method_of_a_primitive_is_an_orphan_method() {
    let checked = attach(&[("src/main.sol", "pub int::double(&this) int => 2\nmain() {}")]);

    let faults = resolve_faults(&checked);
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(matches!(
        &faults[0].kind,
        ResolveFaultKind::OrphanMethod { receiver } if &**receiver == "int"
    ));
}

#[test]
fn a_private_method_of_a_primitive_is_fine() {
    let checked = attach(&[("src/main.sol", "int::double(&this) int => 2\nmain() {}")]);

    assert!(checked.faults.is_empty(), "{:?}", checked.faults);
}

#[test]
fn an_orphan_method_is_reported_at_its_declaration() {
    let checked = attach(&[("src/main.sol", "main() {}\npub int::double(&this) int => 2")]);

    let fault = &checked.faults[0];
    assert_eq!(fault.span().start.line, 2);
}
