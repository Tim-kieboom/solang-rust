//! Operators through impls (GRAMMAR 5.15): on types of the program and on bounded type parameters.

use faults::Faultable;
use interpreter::Value;
use typeck::TypeFaultTag;

use super::interpreter::returns;
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

const POINT: &str = "\
    struct Point(x int, y int)\n";

fn point(rest: &str) -> String {
    format!("{POINT}{rest}")
}

#[test]
fn equality_of_a_type_is_the_eq_of_its_impl() {
    returns(
        &point(
            "Point::impl PartialEq eq(&this, other &Point) bool => this.x == other.x\n\
             g(a Point, b Point) int => if a == b { 1 } else if a != b { 2 } else { 3 }\n\
             f() int => g(Point(x: 1, y: 2), Point(x: 1, y: 3)) * 10 + g(Point(x: 1, y: 0), Point(x: 2, y: 0))",
        ),
        Value::Int(12),
    );
}

#[test]
fn an_ordering_is_written_once() {
    returns(
        &format!(
            "import std.cmp.Ordering\n{POINT}{}",
            "Point::impl PartialEq eq(&this, other &Point) bool => this.x == other.x\n\
             Point::impl PartialOrd partialCmp(&this, other &Point) ?Ordering =>\n    \
                 if this.x < other.x { .Some(.Less) } else if this.x == other.x { .Some(.Equal) } else { .Some(.Greater) }\n\
             bit(holds bool, value int) int => if holds { value } else { 0 }\n\
             f() int {\n    a := Point(x: 1, y: 0)\n    b := Point(x: 2, y: 0)\n    bit(a < b, 1) + bit(a <= b, 10) + bit(a > b, 100) + bit(a >= b, 1000) + bit(a >= a, 10000)\n}"
        ),
        Value::Int(10011),
    );
}

#[test]
fn arithmetic_is_the_method_of_its_trait() {
    returns(
        &point(
            "Point::impl AutoClone {}\n\
             Point::impl Add {\n    type Output := Point\n    add(this, right Point) This.Output => Point(x: this.x + right.x, y: this.y + right.y)\n}\n\
             Point::impl Sub {\n    type Output := Point\n    sub(this, right Point) This.Output => Point(x: this.x - right.x, y: this.y - right.y)\n}\n\
             f() int {\n    mut a := Point(x: 1, y: 2) + Point(x: 10, y: 20)\n    b := a - Point(x: 0, y: 0) - a - a\n    a += Point(x: 100, y: 0)\n    a.x * 1000 + a.y + b.x\n}",
        ),
        Value::Int(111011),
    );
}

#[test]
fn a_compound_assignment_prefers_its_own_impl() {
    returns(
        &point(
            "Point::impl AddAssign addAssign(&mut this, right Point) { this.x += right.x * 2 }\n\
             f() int {\n    mut a := Point(x: 1, y: 0)\n    a += Point(x: 3, y: 0)\n    a.x\n}",
        ),
        Value::Int(7),
    );
}

#[test]
fn a_bound_gives_its_operators() {
    returns(
        "larger<T: PartialOrd>(a T, b T) T => if a > b { a } else { b }\n\
         same<T: PartialEq>(a T, b T) int => if a == b { 1 } else { 0 }\n\
         f() int => larger(3, 9) * 100 + same(4, 4) * 10 + int.(larger(2u8, 1u8))",
        Value::Int(912),
    );
}

#[test]
fn max_and_min_run() {
    returns("f() int => max(3, 9) * 10 + min(3, 9)", Value::Int(93));
}

/// The tags of the type faults of a crate, which is called `name` and compiled with `std` unless it is it.
pub(super) fn faults(name: &str, source: &str) -> Vec<TypeFaultTag> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    let mut compiler = Compiler::new(Mode::Normal);
    if name != "std" {
        compiler.load_standard().expect("std");
    }
    compiler
        .compile_crate_with(name, "<crate>", &file_system)
        .expect("compiled");
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect()
}

#[test]
fn a_type_without_the_impl_has_no_operator() {
    assert_eq!(
        faults(
            "app",
            &point("#[no(PartialEq)] struct Lock()\nf(a Lock, b Lock) bool => a == b")
        ),
        [TypeFaultTag::NotYetSupported]
    );
}

#[test]
fn only_std_binds_an_operator() {
    assert_eq!(
        faults(
            "app",
            "trait Same {\n    #[operator(\"==\")]\n    same(&this, other &This) bool\n}"
        ),
        [TypeFaultTag::OperatorOutsideStd]
    );
}

#[test]
fn a_binding_is_one_operator_on_one_trait_method() {
    assert_eq!(
        faults("std", "#[operator(\"+\")]\npub f() {}"),
        [TypeFaultTag::OperatorNotOnTraitMethod]
    );
    assert_eq!(
        faults(
            "std",
            "pub trait A {\n    #[operator(\"<>\")]\n    a(&this)\n}"
        ),
        [TypeFaultTag::UnknownOperator]
    );
    assert_eq!(
        faults(
            "std",
            "pub trait A {\n    #[operator(\"+\")]\n    a(&this)\n    #[operator(\"+\")]\n    b(&this)\n}"
        ),
        [TypeFaultTag::DuplicateOperator]
    );
}

#[test]
fn a_bounded_sum_runs_the_impl_of_a_primitive() {
    returns(
        "twice<T: Add + AutoClone>(value T) T.Output => value + value\n\
         total<T: AddAssign>(mut value T, step T) T {\n    value += step\n    value\n}\n\
         struct Flag(on bool)\nFlag::impl Not {\n    type Output := Flag\n    not(this) This.Output => Flag(on: !this.on)\n}\n\
         Flag::impl AddAssign addAssign(&mut this, other Flag) { this.on = this.on || other.on }\n\
         f() int {\n    flag := !Flag(on: false)\n    sum := total(Flag(on: false), flag)\n    twice(21int) + if sum.on { 100 } else { 0 }\n}",
        Value::Int(142),
    );
}

#[test]
fn an_operand_is_read_through_one_reference_and_no_more() {
    // GRAMMAR 5.15 (O47): `&` of the primitive
    assert_eq!(faults("app", "f(a &int) int => a + 1"), []);
    assert_eq!(
        faults("app", "f(a &&int) int => a + 1"),
        [TypeFaultTag::MismatchedOperands]
    );
}

#[test]
fn an_std_without_a_lang_item_says_which_is_missing() {
    assert_eq!(
        faults("std", "f() { a := \"x\" }"),
        [TypeFaultTag::MissingLangItem]
    );
}

#[test]
fn a_float_is_raised_to_a_power() {
    returns(
        "f() int {\n    base := 2.0\n    int.lossy(base ** 10.0 + (-2.0) ** 2.0)\n}",
        Value::Int(1028),
    );
}

#[test]
fn a_function_that_never_returns_gives_a_result_of_any_type() {
    returns(
        "g() str => todo(\"x\")\nf() int {\n    if 1 == 2 {\n        s := g()\n        println(&s)\n    }\n    4\n}",
        Value::Int(4),
    );
}
