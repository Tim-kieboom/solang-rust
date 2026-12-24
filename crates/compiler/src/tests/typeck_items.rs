//! The type of each item, end to end: source in, the printed THIR and the faults out. The sources follow the
//! `ok` lines of GRAMMAR sections 2 and 3.

use ast::CrateId;
use faults::Faultable;
use thir::{Item, Thir, Type};
use typeck::{TypeFault, TypeFaultTag};
use utils::{collections::array::Arr, visualize::Writer};
use vocab::InternalType;

use crate::{CompileFault, Compiler, MemoryFileSystem, Mode, Target};

/// `source` compiled as a crate, `std` loaded.
pub(super) fn compiled(source: &str) -> (Compiler, CrateId) {
    compiled_files(&[("<crate>/src/main.sol", source)])
}

/// The files of a crate compiled, `std` loaded.
fn compiled_files(files: &[(&str, &str)]) -> (Compiler, CrateId) {
    compiled_for(Target::default(), files)
}

/// [`compiled_files`] for `target`.
pub(super) fn compiled_for(target: Target, files: &[(&str, &str)]) -> (Compiler, CrateId) {
    let mut file_system = MemoryFileSystem::new();
    for (path, source) in files {
        file_system.file(path, source);
    }
    let mut compiler = Compiler::new(Mode::Normal).with_target(target);
    compiler.load_standard().expect("std");
    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    // only lowering, typeck and layout may have faults: a source that does not parse would test nothing
    assert!(
        compiler.faults().iter().all(|fault| matches!(
            fault,
            CompileFault::Lower(_)
                | CompileFault::Type(_)
                | CompileFault::Layout(_)
                | CompileFault::Build(_)
        )),
        "{files:?}\n{:?}",
        compiler
            .faults()
            .iter()
            .map(|fault| fault.message())
            .collect::<Vec<_>>()
    );
    (compiler, krate)
}

/// What compiling made of the crate: its THIR and its type faults.
fn check(compiler: &Compiler, krate: CrateId) -> (&Thir, Vec<&TypeFault>) {
    let thir = compiler
        .crate_data(krate)
        .and_then(|data| data.thir())
        .expect("typed");
    let faults = compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Type(fault) => Some(fault),
            _ => None,
        })
        .collect();
    (thir, faults)
}

/// The THIR of `source` as text, the tags of the type faults and the source text each one points at.
fn typed(source: &str) -> (String, Vec<TypeFaultTag>, Vec<String>) {
    let (compiler, krate) = compiled(source);
    let (thir, faults) = check(&compiler, krate);
    let text = thir::visualize::thir_to_code(thir, compiler.crates());

    let tags = faults.iter().map(|fault| fault.kind().tag()).collect();
    let texts = faults
        .iter()
        .map(|fault| {
            let span = fault.span();
            let line = source.lines().nth(span.start.line - 1).expect("the line");
            let end = if span.end.line == span.start.line {
                span.end.offset
            } else {
                line.len()
            };
            line[span.start.offset..end].to_string()
        })
        .collect();
    (text, tags, texts)
}

/// The bodies of `source` as text, and the tags of the type faults.
pub(super) fn typed_bodies(source: &str) -> (String, Vec<TypeFaultTag>) {
    typed_crate(&[("<crate>/src/main.sol", source)])
}

/// [`typed_bodies`] for a crate of several files.
pub(super) fn typed_crate(files: &[(&str, &str)]) -> (String, Vec<TypeFaultTag>) {
    let (compiler, krate) = compiled_files(files);
    let (thir, faults) = check(&compiler, krate);
    let text = thir::visualize::bodies_to_code(thir, compiler.crates());
    (
        text,
        faults.iter().map(|fault| fault.kind().tag()).collect(),
    )
}

/// `source` types without faults and prints as `expected`.
fn assert_types(source: &str, expected: &str) {
    let (text, tags, _) = typed(source);
    assert!(tags.is_empty(), "{tags:?}\n{source}\n{text}");
    assert_eq!(text, expected, "{source}");
}

/// Every type fault of `source` is `NotYetSupported`, and there are `count` of them.
fn assert_not_yet(source: &str, count: usize) {
    let (text, tags, _) = typed(source);
    assert_eq!(
        tags,
        vec![TypeFaultTag::NotYetSupported; count],
        "{source}\n{text}"
    );
}

#[test]
fn a_function_has_the_types_of_its_parameters_and_result() {
    assert_types(
        "add(a int, mut b i32) int => a\npub main() {}",
        "add(a int, mut b i32) int\nmain() none\n",
    );
}

#[test]
fn a_struct_has_the_types_of_its_fields_and_its_methods_their_receiver() {
    assert_types(
        "struct Point(x int, y f64)\n\
         Point::{\n    \
             read(&this) int => 0\n    \
             set(&mut this, x int) {}\n    \
             take(mut this) Point => this\n    \
             origin(p Point) Point => p\n\
         }",
        "struct Point(x int, y f64)\n\
         Point::read(&this) int\n\
         Point::set(&mut this, x int) none\n\
         Point::take(mut this) Point\n\
         Point::origin(p Point) Point\n",
    );
}

#[test]
fn references_pointers_tuples_and_arrays_keep_their_shape() {
    assert_types(
        "f(a &str, b &mut [20]u8, c [&]int, d (int, bool), e *u8, g [dyn]char) {}",
        "f(a &str, b &mut [20]u8, c &[..]int, d (int, bool), e *u8, g [dyn]char) none\n",
    );
}

#[test]
fn an_alias_is_the_type_it_names_and_a_distinct_type_is_its_own() {
    assert_types(
        "type Id := uint\ntype Other := Id\ntype Meters := distinct f64\nf(a Id, b Other, c Meters) {}",
        "type Id := uint\n\
         type Other := uint\n\
         type Meters := distinct f64\n\
         f(a uint, b uint, c Meters) none\n",
    );
}

#[test]
fn equal_types_have_one_id() {
    let (compiler, krate) = compiled("type Id := uint\nf(a &Id, b &uint, c &mut uint) {}");
    let (thir, _) = check(&compiler, krate);

    let signature = thir
        .items()
        .find_map(|(_, item)| match item {
            thir::Item::Function(signature) => Some(signature),
            _ => None,
        })
        .expect("the function");
    let types: Vec<_> = signature
        .parameters
        .iter()
        .map(|parameter| parameter.r#type)
        .collect();

    assert_eq!(types[0], types[1]);
    assert_ne!(types[0], types[2]);
}

#[test]
fn a_constant_with_a_written_type_has_it() {
    assert_types("const LIMIT u8 := 10", "const LIMIT u8\n");
}

#[test]
fn a_name_that_did_not_resolve_is_not_reported_again() {
    let (text, tags, _) = typed("f(a Missing) {}");

    assert!(tags.is_empty(), "{tags:?}");
    assert_eq!(text, "f(a <error>) none\n");
}

#[test]
fn what_the_checker_cannot_type_yet_is_one_fault_each() {
    assert_not_yet("f<T>(x T) T => x", 1);
    assert_not_yet("struct Stack<T>(top T)", 1);
    assert_not_yet("enum Color (Red, Green)", 1);
    assert_not_yet("trait Named {\n    name(&this) int\n}", 1);
    assert_not_yet("struct Data(v int)\ntrait A {}\nData::impl A {}", 2);
    assert_not_yet("type Percent := u8 limit 0..=100", 1);
    assert_not_yet("async f() {}", 1);
}

#[test]
fn a_type_the_checker_cannot_do_yet_is_reported_where_it_is_written() {
    let (text, tags, texts) = typed("f(a int, b ?int) {}");

    assert_eq!(tags, [TypeFaultTag::NotYetSupported]);
    assert_eq!(texts, ["?int"]);
    assert_eq!(text, "f(a int, b <error>) none\n");
}

#[test]
fn a_use_of_a_generic_type_is_not_yet_supported() {
    // one fault for the generic struct, one for the use of it
    assert_not_yet("struct Stack<T>(top T)\nf(s Stack<int>) {}", 2);
}

/// GRAMMAR has no fault name for this yet (docs/TODO.md), it must only not hang.
#[test]
fn an_alias_that_names_itself_ends() {
    let (text, tags, _) = typed("type A := B\ntype B := A\nf(x A) {}");

    assert!(!tags.is_empty(), "{text}");
    assert!(
        tags.iter().all(|tag| *tag == TypeFaultTag::NotYetSupported),
        "{tags:?}"
    );
    assert!(text.contains("f(x <error>) none"), "{text}");
}

#[test]
fn a_distinct_type_may_name_itself() {
    // a `distinct` type is nominal, so naming it does not ask what it holds; what that does to its size is
    // for layout to say
    for source in [
        "type List := distinct (&List, u8)\nf(l List) {}",
        "type Nest := distinct (Nest, u8)",
        "type List := distinct (&Next, u8)\ntype Next := List",
        "type Next := List\ntype List := distinct (&Next, u8)",
    ] {
        let (_, tags, _) = typed(source);
        assert!(tags.is_empty(), "{tags:?}\n{source}");
    }
}

#[test]
fn type_parameters_and_arguments_are_printed() {
    // nothing writes them yet: generics do
    let (compiler, krate) = compiled("struct Pair(left int)\nf(a Pair) {}");
    let data = compiler.crate_data(krate).expect("compiled");
    let mut thir = data.thir().expect("typed").clone();
    let def = thir
        .items()
        .find_map(|(def, item)| matches!(item, Item::Struct(_)).then_some(def))
        .expect("`Pair`");
    let parameter = thir.intern(Type::Parameter {
        index: 0,
        name: "T".into(),
    });
    let int = thir.intern(Type::Primitive(InternalType::Int));
    let pair = thir.intern(Type::Named {
        def,
        arguments: Arr::from_vec(vec![parameter, int]),
    });

    let mut writer = Writer::new();
    thir::visualize::write_type(&mut writer, thir.types(), compiler.crates(), pair);
    assert_eq!(writer.finish(), "Pair<T, int>");
}
