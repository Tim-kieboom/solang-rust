//! Traits with type parameters (GRAMMAR 2.3, 5.26): a bound and an impl name their arguments, and the impls of
//! one trait for one type are told apart by them.

use interpreter::Value;

use super::{fault_explain::names_of, interpreter::returns};

const GIVES: &str = "trait Gives<T> { give(&this) T }\nstruct Seven()\nSeven::impl Gives<int> give(&this) int => 7\n";

#[test]
fn a_bound_names_the_arguments_of_a_trait() {
    returns(
        &format!(
            "{GIVES}take<S: Gives<int>>(source &S) int => source.give()\nf() int => take(&Seven())"
        ),
        Value::Int(7),
    );
}

#[test]
fn an_impl_of_other_arguments_does_not_meet_a_bound() {
    assert_eq!(
        names_of(&format!(
            "{GIVES}take<S: Gives<bool>>(source &S) bool => source.give()\nf() bool => take(&Seven())"
        )),
        ["BoundNotMet"]
    );
}

#[test]
fn the_impls_of_a_trait_are_told_apart_by_their_arguments() {
    let source = "trait Like<R> { like(&this, other R) int }\nstruct Seven()\nSeven::{\n    impl Like<int> like(&this, other int) int => other\n    impl Like<bool> like(&this, other bool) int => if other { 100 } else { 200 }\n}\nask<S: Like<R>, R>(of &S, with R) int => of.like(with)\nf() int => ask(&Seven(), 3) + ask(&Seven(), true) + ask(&Seven(), false)";
    returns(source, Value::Int(303));
}

#[test]
fn a_parameter_of_a_trait_has_its_default() {
    returns(
        "trait Same<R = This> { same(&this, other &R) bool }\nstruct Id(n int)\nId::impl Same same(&this, other &Id) bool => this.n == other.n\nask<T: Same>(a &T, b &T) int => if a.same(b) { 1 } else { 2 }\nf() int => ask(&Id(n: 1), &Id(n: 1))",
        Value::Int(1),
    );
}

#[test]
fn a_trait_may_have_type_parameters() {
    assert!(names_of("trait Named<T> {}").is_empty());
}
