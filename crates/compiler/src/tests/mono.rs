//! Monomorphization from `main` (pipeline plan): one instance per set of types, and what runs away is stopped.

use faults::Faultable;
use layout::LayoutFaultTag;
use mono::MonoFaultTag;

use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

fn faults(source: &str) -> Vec<String> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/main.sol", source);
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
