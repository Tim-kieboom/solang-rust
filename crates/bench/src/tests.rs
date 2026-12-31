use compiler::{Compiler, MemoryFileSystem, Mode};

use crate::corpus::{MULTIPLES, SHAPES};

/// The faults of compiling `source` as the `main` of a package.
fn faults(source: &str) -> Vec<String> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/main.sol", source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("shape", "<crate>", &file_system)
        .expect("compiled");
    compiler
        .faults()
        .iter()
        .map(|fault| format!("{fault:?}"))
        .collect()
}

#[test]
fn every_shape_compiles_without_faults() {
    for shape in SHAPES {
        let source = shape.source(shape.n);
        assert_eq!(
            faults(&source),
            Vec::<String>::new(),
            "{}\n{source}",
            shape.name
        );
    }
}

#[test]
fn a_shape_grows_with_its_size() {
    for shape in SHAPES {
        let lengths: Vec<_> = MULTIPLES
            .iter()
            .map(|multiple| shape.source(shape.n * multiple).len())
            .collect();
        assert!(
            lengths.is_sorted() && lengths[0] < lengths[2],
            "{}: {lengths:?}",
            shape.name
        );
    }
}

#[test]
fn the_packages_are_named_by_shape_and_size() {
    assert_eq!(SHAPES[0].package(4), "functions-4n");
}
