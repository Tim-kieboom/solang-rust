//! Functions declared inside a body (GRAMMAR 4.5), typed and run. How they are lowered is in `lower_nested`.

use faults::Faultable;
use interpreter::Value;
use lowering::LowerFaultTag;
use typeck::TypeFaultTag;

use super::interpreter::returns;
use super::typeck_items::{compiled, typed_bodies};
use crate::CompileFault;

fn type_faults(source: &str) -> Vec<TypeFaultTag> {
    typed_bodies(source).1
}

fn lower_faults(source: &str) -> Vec<LowerFaultTag> {
    let (compiler, _) = compiled(source);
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
fn a_nested_function_runs() {
    returns(
        "f() int {\n    double(x int) int => x * 2\n    double(21)\n}",
        Value::Int(42),
    );
}

#[test]
fn a_nested_function_is_called_above_its_declaration_and_by_itself() {
    returns(
        "f() int {\n    first := sum(4)\n    sum(n int) int => if n == 0 {0} else {n + sum(n - 1)}\n    first\n}",
        Value::Int(10),
    );
}

#[test]
fn nested_functions_call_each_other_and_the_items_of_the_package() {
    returns(
        "one() int => 1\nf() int {\n    even(n int) bool => if n == 0 {true} else {odd(n - one())}\n    odd(n int) bool => if n == 0 {false} else {even(n - one())}\n    if even(4) {1} else {0}\n}",
        Value::Int(1),
    );
}

#[test]
fn a_nested_function_declares_nested_functions() {
    returns(
        "f() int {\n    outer(x int) int {\n        inner(y int) int => y + 1\n        inner(x) * 10\n    }\n    outer(1)\n}",
        Value::Int(20),
    );
}

#[test]
fn a_nested_function_of_a_method_runs() {
    returns(
        "struct S(x int)\nS::{\n    get(&this) int {\n        twice(v int) int => v * 2\n        twice(this.x)\n    }\n}\nf() int => S(x: 4).get()",
        Value::Int(8),
    );
}

#[test]
fn two_nested_functions_of_one_name_are_two_functions() {
    returns(
        "f() int {\n    a := {\n        g() int => 1\n        g()\n    }\n    b := {\n        g() int => 2\n        g()\n    }\n    a * 10 + b\n}",
        Value::Int(12),
    );
}

#[test]
fn a_nested_function_has_default_arguments() {
    returns(
        "f() int {\n    add(a int, b int = a + 1) int => a * 10 + b\n    add(1) * 100 + add(2, 0)\n}",
        Value::Int(1220),
    );
}

#[test]
fn a_generic_nested_function_runs_for_each_type() {
    returns(
        "f() int {\n    same<T>(x T) T => x\n    if same(true) {same(7)} else {0}\n}",
        Value::Int(7),
    );
}

#[test]
fn a_generic_nested_function_has_its_bounds() {
    returns(
        "trait Twice { twice(&this) int }\nstruct S(x int)\nS::impl Twice { twice(&this) int => this.x * 2 }\nf() int {\n    call<T: Twice>(value &T) int => value.twice()\n    s := S(x: 6)\n    call(&s)\n}",
        Value::Int(12),
    );
}

#[test]
fn a_generic_nested_function_in_a_generic_function() {
    returns(
        "outer<T>(x T) T {\n    same<U>(y U) U => y\n    same(x)\n}\nf() int => outer(3)",
        Value::Int(3),
    );
}

#[test]
fn a_nested_function_returns_a_reference_it_was_given() {
    returns(
        "f() int {\n    pick(x &int) &int => x\n    n := 5\n    *pick(&n)\n}",
        Value::Int(5),
    );
}

#[test]
fn the_body_of_a_nested_function_is_typed() {
    assert_eq!(
        type_faults("f() {\n    g() int => true\n}"),
        [TypeFaultTag::MismatchedTypes]
    );
    assert_eq!(
        type_faults("f() {\n    g(x int) {}\n    g(true)\n}"),
        [TypeFaultTag::MismatchedTypes]
    );
}

#[test]
fn a_nested_function_does_not_see_the_outer_this_type() {
    // GRAMMAR 4.5
    assert_eq!(
        lower_faults("struct S(x int)\nS::{\n    get(&this) {\n        g(v This) {}\n    }\n}"),
        [LowerFaultTag::UnknownName]
    );
}

#[test]
fn a_nested_function_hides_no_item_and_no_name_of_the_prelude() {
    // GRAMMAR 4.5
    assert_eq!(
        lower_faults("struct Point(x int)\nf() {\n    Point() {}\n}"),
        [LowerFaultTag::ShadowedName]
    );
    assert_eq!(
        lower_faults("f() {\n    println() {}\n}"),
        [LowerFaultTag::ShadowedName]
    );
}

#[test]
fn a_nested_function_of_a_generic_impl_and_of_a_trait_default_runs() {
    returns(
        "struct S<T>(x T)\nS<T>::{\n    one(&this) int {\n        g<U>(v U) U => v\n        g(1)\n    }\n}\ntrait Named {\n    size(&this) int {\n        two() int => 2\n        two()\n    }\n}\nstruct P(x int)\nP::impl Named {}\nf() int => S(x: true).one() * 10 + P(x: 0).size()",
        Value::Int(12),
    );
}

#[test]
fn ownership_is_checked_inside_a_nested_function() {
    let (compiler, _) = compiled(
        "struct S(x int)\ntake(s S) {}\nf() {\n    g(s S) {\n        take(s)\n        take(s)\n    }\n}",
    );
    let moves: Vec<_> = compiler
        .faults()
        .iter()
        .filter(|fault| matches!(fault, CompileFault::Move(_)))
        .collect();

    assert_eq!(moves.len(), 1, "{:?}", compiler.faults().len());
}

#[test]
fn a_nested_function_is_printed_with_the_name_of_the_function_around_it() {
    let (text, _) = typed_bodies("f() int {\n    g() int => 1\n    g()\n}");

    assert!(text.contains("f.g()"), "{text}");
}
