//! Types named through their package (GRAMMAR 3, 5.43).

use faults::Faultable;
use interpreter::Value;
use lowering::LowerFaultTag;

use super::interpreter::run_f;
use super::typeck_items::compiled_for;
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode, Target};

const UTIL: (&str, &str) = (
    "<crate>/src/util/util.sol",
    "pub struct Point(pub x int)::{ pub struct Open(pub x int) }
pub struct Wrap<T>(pub value T)
pub trait Twice { twice(&this) int }
struct Hidden(x int)
pub double(x int) int => x * 2
",
);

#[test]
fn a_type_is_named_through_its_package() {
    for main in [
        "import crate.util\nf() int => read(&util.Point(x: 42))\nread(p &util.Point) int => p.x",
        "f() int => read(&Point(x: 42))\nimport crate.util.{Point}\nread(p &crate.util.Point) int => p.x",
        "import crate.util\nf() int => read(&util.Point.Open(x: 42))\nread(p &util.Point.Open) int => p.x",
        "import crate.util\nf() int => read(&util.Wrap(value: 42))\nread(w &util.Wrap<int>) int => w.value",
        "import crate.util\nf() int {\n    p util.Point := util.Point(x: 42)\n    p.x\n}",
        "import crate.util\nimport crate.util.{Point, Twice}\nPoint::impl util.Twice { twice(&this) int => this.x * 2 }\nf() int => Point(x: 21).twice()",
        "struct Own(x int)\nf() int => read(&Own(x: 42))\nread(o &crate.Own) int => o.x",
        "struct Own(x int)\nf() int => read(&Own(x: 42))\nread(o &crate.this.Own) int => o.x",
    ] {
        let (compiler, krate) =
            compiled_for(Target::default(), &[("<crate>/src/lib.sol", main), UTIL]);

        let messages: Vec<_> = compiler.faults().iter().map(|it| it.message()).collect();
        assert!(messages.is_empty(), "{messages:?}\n{main}");
        assert_eq!(
            run_f(&compiler, krate, Target::default()),
            Ok(Value::Int(42)),
            "{main}"
        );
    }
}

#[track_caller]
fn lower_faults(main: &str) -> Vec<LowerFaultTag> {
    let (compiler, _) = compiled_for(Target::default(), &[("<crate>/src/lib.sol", main), UTIL]);
    compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Lower(fault) => Some(fault.kind().tag()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_qualified_name_that_is_no_type_is_a_fault() {
    for main in [
        "import crate.util\nf(p &util.Missing) {}",
        "import crate.util\nf(p &util.Hidden) {}",
        "f(p &crate.util.Missing) {}",
        "f(p &crate.missing.Point) {}",
    ] {
        assert_eq!(lower_faults(main), [LowerFaultTag::Resolve], "{main}");
    }
}

#[test]
fn a_type_of_another_crate_is_named_from_extern() {
    assert_eq!(lower_faults("f(file &extern.std.fs.File) {}"), []);
}

#[test]
fn an_expression_starts_at_a_root() {
    for main in [
        "f() int => crate.util.double(21)",
        "f() int => crate.this.own()\nown() int => 42",
        "f() int => crate.util.Point(x: 42).x",
        "f() int => crate.util.Point.Open(x: 42).x",
        "f() int {\n    crate.util.double(1)\n    p := crate.util.Point(x: crate.util.double(21))\n    p.x\n}",
        "f() int => extern.app.util.double(21)",
    ] {
        let (compiler, krate) =
            compiled_for(Target::default(), &[("<crate>/src/lib.sol", main), UTIL]);

        let messages: Vec<_> = compiler.faults().iter().map(|it| it.message()).collect();
        assert!(messages.is_empty(), "{messages:?}\n{main}");
        assert_eq!(
            run_f(&compiler, krate, Target::default()),
            Ok(Value::Int(42)),
            "{main}"
        );
    }
}

#[test]
fn a_rooted_expression_that_names_nothing_is_a_fault() {
    for main in [
        "f() { crate.util.missing() }",
        "f() { x := crate.missing.Point(x: 1) }",
    ] {
        assert_eq!(lower_faults(main), [LowerFaultTag::Resolve], "{main}");
    }
}

#[test]
fn a_method_head_names_its_type_through_a_package() {
    for main in [
        "import crate.util\nutil.Point::twice(&this) int => this.x * 2\nf() int => util.Point(x: 21).twice()",
        "crate.util.Point::twice(&this) int => this.x * 2\nf() int => crate.util.Point(x: 21).twice()",
        "crate.util.Point::{ twice(&this) int => this.x * 2 }\nf() int => crate.util.Point(x: 21).twice()",
        "crate.util.Point.Open::twice(&this) int => this.x * 2\nf() int => crate.util.Point.Open(x: 21).twice()",
        "crate.util.Wrap<T>::get(&this) &T => &this.value\nf() int => *crate.util.Wrap(value: 42).get()",
        "struct Own(x int)\ncrate.this.Own::get(&this) int => this.x\nf() int => Own(x: 42).get()",
        "import crate.util.{Twice}\ncrate.util.Point::impl Twice { twice(&this) int => this.x * 2 }\nf() int => crate.util.Point(x: 21).twice()",
    ] {
        let (compiler, krate) =
            compiled_for(Target::default(), &[("<crate>/src/lib.sol", main), UTIL]);

        let messages: Vec<_> = compiler.faults().iter().map(|it| it.message()).collect();
        assert!(messages.is_empty(), "{messages:?}\n{main}");
        assert_eq!(
            run_f(&compiler, krate, Target::default()),
            Ok(Value::Int(42)),
            "{main}"
        );
    }
}

#[test]
fn a_method_head_that_names_no_type_is_a_fault() {
    for main in [
        "crate.util.Missing::get(&this) {}",
        "crate.util.Point.Missing::get(&this) {}",
    ] {
        // the fault is one of resolve, which `compiled_for` does not let through
        let mut file_system = MemoryFileSystem::new();
        file_system.file("<crate>/src/lib.sol", main);
        file_system.file(UTIL.0, UTIL.1);
        let mut compiler = Compiler::new(Mode::Normal);
        compiler.load_standard().expect("std");
        compiler
            .compile_crate_with("app", "<crate>", &file_system)
            .expect("compiles");

        let unresolved = compiler
            .faults()
            .iter()
            .any(|fault| matches!(fault, CompileFault::Resolve(_)));
        assert!(unresolved, "{main}");
    }
}
