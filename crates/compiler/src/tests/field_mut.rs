//! Who may read and assign a field (GRAMMAR 2.6, O189): `mut` says assignable wherever the field is
//! readable, `mut(crate)` in the crate, which also makes it readable there.

use faults::{FaultMode, Faultable};
use parser::FaultTag;
use typeck::TypeFaultTag::{self, AssignToPrivateField, PrivateFieldUpdate, PrivateItem};

use super::typeck_items::typed_crate;
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

/// A struct with a field of each row of the table in GRAMMAR 2.6, named after who may assign it.
const SHAPES: &str = "pub struct Point(\n    \
    pub mut all int = 0,\n    \
    pub mut(crate) within int = 0,\n    \
    pub seen int = 0,\n    \
    mut(crate) hidden int = 0,\n    \
    own int = 0,\n\
)\n\
pub make() Point => Point(..)\n";

/// The type faults of `body` in a package that is not the one of [`SHAPES`], in the same crate.
fn in_the_crate(body: &str) -> Vec<TypeFaultTag> {
    let main = format!("import crate.shapes.{{Point, make}}\n{body}\n");
    let (_, tags) = typed_crate(&[
        (super::root_file(&main), &main),
        ("<crate>/src/shapes/shapes.sol", SHAPES),
    ]);
    tags
}

/// The type faults of `body` in a crate that depends on the crate of [`SHAPES`].
fn in_another_crate(body: &str) -> Vec<TypeFaultTag> {
    let main = format!("import shapes.{{Point, make}}\n{body}\n");
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<shapes>/src/lib.sol", SHAPES);
    file_system.file("<crate>/src/lib.sol", &main);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    for (name, folder) in [("shapes", "<shapes>"), ("app", "<crate>")] {
        compiler
            .compile_crate_with(name, folder, &file_system)
            .expect("compiles");
    }
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(typed) => typed.kind().tag(),
            other => panic!("{other:?}\n{body}"),
        })
        .collect()
}

#[test]
fn mut_crate_lets_the_crate_read_and_assign() {
    assert_eq!(
        in_the_crate("f(mut p Point) { p.hidden = p.hidden + 1 }"),
        []
    );
    assert_eq!(
        in_the_crate("f(mut p Point) { p.within = p.within + 1 }"),
        []
    );
    assert_eq!(in_the_crate("f(mut p Point) { p.all = p.all + 1 }"), []);
    assert_eq!(in_the_crate("f() { _ := Point(hidden: 1, ..) }"), []);
    assert_eq!(in_the_crate("f() { _ := make().own }"), [PrivateItem]);
    assert_eq!(
        in_the_crate("f(mut p Point) { p.seen = 1 }"),
        [AssignToPrivateField]
    );
}

#[test]
fn another_crate_assigns_only_a_pub_mut_field() {
    assert_eq!(in_another_crate("pub f(mut p Point) { p.all += 1 }"), []);
    for field in ["within", "seen"] {
        assert_eq!(
            in_another_crate(&format!("pub f(mut p Point) {{ p.{field} = 1 }}")),
            [AssignToPrivateField],
            "{field}"
        );
    }
    assert_eq!(
        in_another_crate("pub f() { _ := make().hidden }"),
        [PrivateItem]
    );
}

#[test]
fn an_update_in_another_crate_needs_pub_mut_on_each_field() {
    let update = "pub f(p Point) { _ := Point(all: 1, within: 2, seen: 3, ..p) }";
    // `hidden` and `own` are filled from `p`
    assert_eq!(
        in_another_crate(update),
        [PrivateFieldUpdate, PrivateFieldUpdate]
    );
}

fn faults_of(source: &str) -> Vec<CompileFault> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/lib.sol", source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    compiler.faults().to_vec()
}

#[test]
fn a_visibility_that_mut_already_gives_is_a_warning() {
    for field in ["pub(crate) mut(crate) n int", "mut n int"] {
        let faults = faults_of(&format!("pub struct P({field})"));
        let [CompileFault::Parse(fault)] = &faults[..] else {
            panic!("{field}: {faults:?}");
        };
        assert_eq!(fault.kind.tag(), FaultTag::RedundantVisibility, "{field}");
        assert_eq!(fault.mode, FaultMode::Warning, "{field}");
    }
    for field in [
        "mut(crate) n int",
        "pub mut n int",
        "pub mut(crate) n int",
        "pub(crate) mut n int",
    ] {
        let faults = faults_of(&format!("pub struct P({field})"));
        assert!(faults.is_empty(), "{field}: {faults:?}");
    }
}
