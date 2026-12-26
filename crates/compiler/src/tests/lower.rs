//! Lowering to the HIR, end to end: source in, the printed HIR and the faults out.

use faults::Faultable;
use lowering::LowerFaultTag;

use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

/// The HIR of `source` as text, and the tags of the lowering faults.
pub(super) fn lowered(source: &str) -> (String, Vec<LowerFaultTag>) {
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    let mut compiler = Compiler::new(Mode::Normal);
    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");

    let map = compiler.crates().get(krate).expect("registered");
    let data = compiler.crate_data(krate).expect("data");
    let text = hir::visualize::hir_to_code(data.hir(), map);
    let earlier: Vec<_> = compiler
        .faults()
        .iter()
        .filter(|fault| !matches!(fault, CompileFault::Lower(_) | CompileFault::Type(_)))
        .collect();

    assert!(earlier.is_empty(), "{source}\n{earlier:?}");
    let tags = compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Lower(fault) => Some(fault.kind().tag()),
            _ => None,
        })
        .collect();
    (text, tags)
}

/// The faults of `source` are exactly `expected`, in order.
pub(super) fn assert_faults(source: &str, expected: &[LowerFaultTag]) {
    let (text, tags) = lowered(source);
    assert_eq!(tags, expected, "{source}\n{text}");
}

#[test]
fn a_function_lowers_to_its_signature_and_a_block_with_the_grouping_of_the_tree() {
    let (text, tags) = lowered("add(a int, b int) int => a + b * 2");

    assert!(tags.is_empty());
    assert_eq!(text, "add(a int, b int) int => {\n    a + (b * 2)\n}\n");
}

#[test]
fn a_for_loop_over_a_collection_is_an_iterator_and_a_match() {
    let (text, tags) = lowered("g(x int) {}\nf(xs [dyn]int) { for x in xs { g(x) } }");

    assert!(tags.is_empty(), "{text}");
    assert!(
        text.contains("mut iterator := IntoIterator.intoIter(xs)"),
        "{text}"
    );
    assert!(
        text.contains("match Iterator.next(&mut iterator) {"),
        "{text}"
    );
    assert!(text.contains("Option.Some(x) => {"), "{text}");
    assert!(text.contains("Option.None => break,"), "{text}");
    assert!(text.contains("// desugared: for loop"), "{text}");
}

#[test]
fn a_for_loop_with_an_index_enumerates() {
    let (text, tags) = lowered("g(i int, x int) {}\nf(xs [dyn]int) { for i, x in xs { g(i, x) } }");

    assert!(tags.is_empty(), "{text}");
    assert!(
        text.contains("Iterator.enumerate(IntoIterator.intoIter(xs))"),
        "{text}"
    );
    assert!(text.contains("Option.Some((i, x)) => {"), "{text}");
}

#[test]
fn a_while_loop_is_a_loop_with_an_if_and_a_break() {
    let (text, tags) = lowered("f(n int) {\n    mut i := 0\n    for i < n { i += 1 }\n}");

    assert!(tags.is_empty(), "{text}");
    assert!(text.contains("if i < n {"), "{text}");
    assert!(text.contains("} else {\n            break"), "{text}");
    assert!(text.contains("// desugared: while loop"), "{text}");
    // `+=` stays a compound assignment: the place is evaluated once
    assert!(text.contains("i += 1"), "{text}");
}

#[test]
fn a_question_mark_is_a_match_on_try_branch() {
    let (text, tags) = lowered("f(v ?int) ?int {\n    x := v?\n    Some(x)\n}");

    assert!(tags.is_empty(), "{text}");
    assert!(text.contains("match Try.branch(v) {"), "{text}");
    assert!(
        text.contains("ControlFlow.Continue(value) => value,"),
        "{text}"
    );
    assert!(
        text.contains("ControlFlow.Break(residual) => return Try.fromResidual(residual),"),
        "{text}"
    );
    assert!(text.contains("Option.Some(x)"), "{text}");
}

#[test]
fn copy_is_a_call_of_the_copy_method() {
    let (text, tags) = lowered("f(v int) int => v.copy");

    assert!(tags.is_empty());
    assert!(text.contains("Copy.copy(v)"), "{text}");
}

#[test]
fn a_closure_names_the_variables_it_captures_and_a_generator_is_a_closure() {
    let (text, tags) = lowered(
        "f(base int, xs [dyn]int) {\n    add := Fn{it + base}\n    ys := [for x in xs => x + base]\n}",
    );

    assert!(tags.is_empty(), "{text}");
    assert!(
        text.contains("Fn{ it => {\n        it + base\n    } }"),
        "{text}"
    );
    assert!(
        text.contains("[for xs => generator{ x => x + base }]"),
        "{text}"
    );
}

#[test]
fn a_closure_of_a_closure_captures_through_the_one_in_between() {
    let (text, tags) = lowered("f(base int) { outer := Fn{ Fn{it + base} } }");

    assert!(tags.is_empty(), "{text}");
    assert!(text.contains("it + base"), "{text}");
}

#[test]
fn a_pattern_as_a_closure_parameter_is_taken_apart_in_the_body() {
    let (text, tags) = lowered("f(xs [dyn](int, int)) { ys := [for (a, b) in xs => a + b] }");

    assert!(tags.is_empty(), "{text}");
    assert!(text.contains("(a, b) := argument"), "{text}");
}

#[test]
fn break_and_continue_need_a_loop_and_a_known_label() {
    assert_faults("f() { 'outer: for { for { break 'outer } } }", &[]);
    assert_faults("f() { break }", &[LowerFaultTag::BreakOutsideLoop]);
    assert_faults("f() { continue }", &[LowerFaultTag::BreakOutsideLoop]);
    assert_faults(
        "f() { for { break 'gone } }",
        &[LowerFaultTag::UnknownLabel],
    );
    // a labelled block is left by `break 'name`, but `continue` needs a loop
    assert_faults("f() { 'block: { break 'block } }", &[]);
}

#[test]
fn a_name_that_is_nothing_is_unknown() {
    assert_faults("f() { y := missing }", &[LowerFaultTag::UnknownName]);
    assert_faults("f(a int) int => a", &[]);
}

#[test]
fn a_local_may_hide_an_outer_local_but_not_one_of_its_own_scope() {
    assert_faults(
        "f() {\n    x := 1\n    x := 2\n}",
        &[LowerFaultTag::ShadowedName],
    );
    assert_faults("f() {\n    x := 1\n    if true { x := 2 }\n}", &[]);
}

#[test]
fn the_alternatives_of_an_or_pattern_bind_the_same_name_once() {
    assert_faults(
        "f(v ?int) int => match v { Some(a) | Some(a) => a, _ => 0 }",
        &[],
    );
}

#[test]
fn a_call_on_a_local_is_a_method_call_and_a_call_on_an_item_is_a_path() {
    let (text, tags) = lowered(
        "struct Shape(sides int)\nmake() int => 1\nuse(p int) {\n    p.double()\n    Shape.make()\n}",
    );

    assert!(tags.is_empty(), "{text}");
    assert!(text.contains("p.double()"), "{text}");
    assert!(text.contains("Shape.make()"), "{text}");
}

#[test]
fn bare_variants_resolve_without_an_import() {
    let (text, tags) = lowered("f(v int) ?int => Some(v)\ng() ?int => None");

    assert!(tags.is_empty(), "{text}");
    assert!(text.contains("Option.Some(v)"), "{text}");
    assert!(text.contains("Option.None"), "{text}");
}

#[test]
fn an_ensures_condition_reads_result_and_the_parameters() {
    let (text, tags) = lowered("f(a int) int ensures result > a => a + 1");

    assert!(tags.is_empty(), "{text}");
}

#[test]
fn a_generic_nested_function_is_not_lowered_yet() {
    assert_faults(
        "f() {\n    inner<T>(x T) T => x\n}",
        &[LowerFaultTag::NotYetLowered],
    );
}

#[test]
fn a_default_sees_only_the_parameters_before_it() {
    // GRAMMAR 5.38
    assert_faults("f(a int, b int = a) {}", &[]);
    assert_faults("f(a int = a) {}", &[LowerFaultTag::UnknownName]);
    assert_faults("f(a int = b, b int = 1) {}", &[LowerFaultTag::UnknownName]);
}

#[test]
fn a_parameter_is_at_fault_once_however_many_defaults_see_it() {
    assert_faults(
        "f(a int, a int, b int = 1, c int = 2) {}",
        &[LowerFaultTag::ShadowedName],
    );
}

/// The lowering faults of a program with `std` and a package `util` beside `main.sol`.
fn faults_beside_util(source: &str) -> Vec<LowerFaultTag> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    file_system.file("<crate>/src/util/util.sol", "pub helper() int => 1");
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Lower(fault) => Some(fault.kind().tag()),
            _ => None,
        })
        .collect()
}

/// GRAMMAR 4.1: a local may not reuse the name of a function or constant of the package, an import or a
/// prelude type.
#[test]
fn a_local_does_not_hide_an_item() {
    let hides = |source: &str| {
        assert_eq!(
            faults_beside_util(source),
            [LowerFaultTag::ShadowedName],
            "{source}"
        );
    };
    hides("ty() int => 1\nf() { ty := 2 }");
    hides("const LIMIT := 1\nf() { LIMIT := 2 }");
    hides("ty() int => 1\nf(ty int) {}");
    hides("ty() int => 1\nf(a int, ty int = 1) {}");
    hides("import crate.util.helper\nf() { helper := 2 }");
    hides("import crate.util.*\nf() { helper := 2 }");
    hides("f() { str := 2 }");
}

#[test]
fn a_local_may_share_a_name_with_what_it_does_not_hide() {
    for source in [
        // a prelude function, a method, a field, a type of the package and `_`
        "f() { println := 2 }",
        "struct P(count int)\nP::size(&this) int => this.count\nf() {\n    count := 1\n    size := 2\n}",
        "struct shape(a int)\nf() { shape := 2 }",
        "_() {}\nf() { _ := 2 }",
    ] {
        assert_eq!(faults_beside_util(source), [], "{source}");
    }
}

#[test]
fn the_type_of_a_closure_parameter_is_looked_up() {
    assert_faults(
        "f() {\n    g := Fn{a Nothing => a}\n}",
        &[LowerFaultTag::UnknownName],
    );
}
