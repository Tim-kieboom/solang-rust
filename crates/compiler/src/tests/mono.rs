//! Monomorphization from `main` (pipeline plan): one instance per set of types, and what runs away is stopped.

use faults::Faultable;
use layout::LayoutFaultTag;
use mono::MonoFaultTag;

use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

pub(super) fn faults(source: &str) -> Vec<String> {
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
        .map(|fault| match fault {
            CompileFault::Mono(fault) => format!("{:?}", fault.kind().tag()),
            CompileFault::Layout(fault) => format!("{:?}", fault.kind().tag()),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn an_instantiation_that_never_ends_is_a_fault() {
    let source = "struct Wrap<T>(value T)\ngrow<T>(x T) {\n    grow(Wrap(value: x))\n}\npub main() {\n    grow(1)\n}";
    assert_eq!(
        faults(source),
        [format!("{:?}", MonoFaultTag::InstantiationTooDeep)]
    );
}

#[test]
fn recursion_with_the_same_types_is_one_instance() {
    let source = "down<T>(x T, n int) {\n    if n > 0 {\n        down(x, n - 1)\n    }\n}\npub main() {\n    down(true, 1000)\n}";
    assert_eq!(faults(source), Vec::<String>::new());
}

#[test]
fn a_generic_struct_that_holds_itself_is_reported_where_the_program_has_it() {
    let source = "struct Node<T>(value T, next Node<T>)\nmake() Node<u8> => make()\npub main() {\n    x := make()\n}";
    assert_eq!(
        faults(source),
        [format!("{:?}", LayoutFaultTag::InfiniteSize)]
    );
}

#[test]
fn the_program_that_runs_has_one_copy_of_a_body_per_set_of_types() {
    let source = "gen<T>(v T) T => v\nunused() {}\npub main() {\n    a := gen(1)\n    b := gen(true)\n    c := gen(2)\n}";
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiled");
    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());

    let code = compiler.monomorphized_to_code(krate).expect("a program");

    assert_eq!(
        code.matches("gen<int>() {\n    _0 int\n").count(),
        1,
        "{code}"
    );
    assert_eq!(
        code.matches("gen<bool>() {\n    _0 bool\n").count(),
        1,
        "{code}"
    );
    assert!(!code.contains("unused"), "{code}");
    assert!(!code.contains(" T"), "{code}");
}
