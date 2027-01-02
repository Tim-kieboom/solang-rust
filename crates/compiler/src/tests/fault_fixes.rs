//! The fixes faults suggest: applied to the source, they give what the person would have written.

use utils::span::SpanLine;

use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

fn faults(source: &str) -> Vec<CompileFault> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/lib.sol", source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    compiler.faults().to_vec()
}

/// The byte where `at` is in `source`: lines count from 1, columns are characters from 0.
fn byte(source: &str, at: SpanLine) -> usize {
    let start: usize = source
        .split_inclusive('\n')
        .take(at.line - 1)
        .map(str::len)
        .sum();
    let line = &source[start..];
    start
        + line
            .char_indices()
            .nth(at.offset)
            .map_or(line.len(), |(byte, _)| byte)
}

/// `source` with each fix of its faults applied to it by itself.
fn fixed(source: &str) -> Vec<String> {
    let mut all = Vec::new();
    for fault in faults(source) {
        for fix in fault.details().fixes() {
            let mut text = source.to_owned();
            let range = byte(source, fix.span.start)..byte(source, fix.span.end);
            text.replace_range(range, &fix.replacement);
            all.push(text);
        }
    }
    all
}

/// The fix of `source` gives `expected`, which has no fault.
fn repairs(source: &str, expected: &str) {
    assert_eq!(fixed(source), [expected], "{source}");
    let left: Vec<_> = faults(expected).iter().map(CompileFault::message).collect();
    assert!(left.is_empty(), "{expected}\n{left:?}");
}

#[test]
fn a_change_of_an_immutable_local_offers_mut() {
    repairs(
        "f() {\n    x := 1\n    x = 2\n}\n",
        "f() {\n    mut x := 1\n    x = 2\n}\n",
    );
    repairs(
        "f(x int) {\n    x = 2\n}\n",
        "f(mut x int) {\n    x = 2\n}\n",
    );
}

#[test]
fn a_value_where_a_reference_is_wanted_offers_the_borrow() {
    repairs(
        "g(a &int) {}\nf() {\n    x := 1\n    g(x)\n}\n",
        "g(a &int) {}\nf() {\n    x := 1\n    g(&x)\n}\n",
    );
    repairs(
        "g(a &mut int) {}\nf() {\n    mut x := 1\n    g(x)\n}\n",
        "g(a &mut int) {}\nf() {\n    mut x := 1\n    g(&mut x)\n}\n",
    );
    // a `&` before `x + 1` would take `x` only
    assert!(fixed("g(a &int) {}\nf() {\n    x := 1\n    g(x + 1)\n}\n").is_empty());
}

// `.copy` is not typed yet, so the result is not compiled
#[test]
fn a_use_after_a_move_offers_a_copy_where_it_moved() {
    for (source, expected) in [
        (
            "f(s str) {\n    take(s)\n    take(s)\n}\ntake(s str) {}\n",
            "f(s str) {\n    take(s.copy)\n    take(s)\n}\ntake(s str) {}\n",
        ),
        (
            "f(s str) {\n    t := s\n    take(s)\n}\ntake(s str) {}\n",
            "f(s str) {\n    t := s.copy\n    take(s)\n}\ntake(s str) {}\n",
        ),
    ] {
        assert_eq!(fixed(source), [expected], "{source}");
    }
}

#[test]
fn an_unknown_name_offers_a_similar_one_that_is_in_scope() {
    repairs(
        "f() int {\n    count := 1\n    cuont\n}\n",
        "f() int {\n    count := 1\n    count\n}\n",
    );
    repairs(
        "length() int => 1\nf() int => lenght()\n",
        "length() int => 1\nf() int => length()\n",
    );
    repairs(
        "struct Point(x int)\nf(p Pont) {}\n",
        "struct Point(x int)\nf(p Point) {}\n",
    );
    assert!(fixed("f() int => zebra\n").is_empty());
}

#[test]
fn an_unknown_member_or_argument_offers_a_similar_one() {
    repairs(
        "struct P(width int)\nf(p P) int => p.widht\n",
        "struct P(width int)\nf(p P) int => p.width\n",
    );
    repairs(
        "struct P(x int)\nP::scale(&this) {}\nf(p P) { p.sclae() }\n",
        "struct P(x int)\nP::scale(&this) {}\nf(p P) { p.scale() }\n",
    );
    assert_eq!(
        fixed("g(count int) {}\nf() { g(cuont: 1) }\n")
            .first()
            .map(String::as_str),
        Some("g(count int) {}\nf() { g(count: 1) }\n")
    );
}

#[test]
fn an_unmet_bound_offers_the_impl() {
    repairs(
        "trait Mark {}\nstruct P(x int)\nmarked<T: Mark>(it T) {}\nf() { marked(P(x: 1)) }\n",
        "trait Mark {}\nstruct P(x int)\nP::impl Mark {}\nmarked<T: Mark>(it T) {}\nf() { marked(P(x: 1)) }\n",
    );
    // there is no declaration of `int` to put it beside
    assert!(fixed("trait Mark {}\nmarked<T: Mark>(it T) {}\nf() { marked(1) }\n").is_empty());
}

#[test]
fn a_map_written_as_a_chain_is_offered_the_arrow() {
    repairs(
        "f(opt ?int) { x := opt.Some{it} }",
        "f(opt ?int) { x := opt->Some{it} }",
    );
}

#[test]
fn a_redundant_visibility_offers_to_remove_it() {
    repairs(
        "pub struct P(pub(crate) mut(crate) n int)\n",
        "pub struct P(mut(crate) n int)\n",
    );
    repairs("pub struct P(mut n int)\n", "pub struct P(n int)\n");
}
