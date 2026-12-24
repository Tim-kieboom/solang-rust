//! Tuple and named tuple literals (GRAMMAR 5.7) follow the list rules of every bracket: a newline before
//! the `)` needs a trailing comma, and one bad item does not lose the others (review, Major).

use super::file::{assert_fault, faults_of, ok};
use crate::FaultTag;

fn body(source: &str) -> String {
    ok(&format!("f() {{\n x := {source}\n}}"))
}

fn fault_in(source: &str, kind: FaultTag) {
    assert_fault(&format!("f() {{\n x := {source}\n}}"), kind);
}

#[test]
fn tuples_and_named_tuples_still_parse() {
    assert!(body("(1, 2)").contains("(1, 2)"));
    assert!(body("(1,)").contains("(1,)"));
    assert!(body("(1)").contains("x := 1"));
    assert!(body("()").contains("x := ()"));
    assert!(body("(id: 1, name:)").contains("(id: 1, name:)"));
    assert!(body("(\n 1,\n 2,\n)").contains("(1, 2)"));
    assert!(body("(\n id: 1,\n name: 2,\n)").contains("(id: 1, name: 2)"));
}

#[test]
fn a_newline_before_the_closer_needs_a_trailing_comma() {
    fault_in("(1,\n 2\n)", FaultTag::NewlineBeforeCloser);
    fault_in("(id: 1,\n name: 2\n)", FaultTag::NewlineBeforeCloser);
}

#[test]
fn a_bad_item_does_not_lose_the_others() {
    // one fault for the bad item, none for the items around it
    assert_eq!(faults_of("f() {\n x := (1, +, 3)\n}").len(), 1);
    assert_eq!(faults_of("f() {\n x := (id: 1, 2, name: 3)\n}").len(), 1);
}

#[test]
fn a_missing_comma_is_one_fault() {
    assert_eq!(faults_of("f() {\n x := (1 2)\n}").len(), 1);
}

#[test]
fn a_broken_item_before_a_closer_on_its_own_line_is_one_fault() {
    // review, Minor: recovery had reported the fault, and `NewlineBeforeCloser` came on top of it
    let faults = super::file::faults_of("f() { g(1 +\n) }");

    assert_eq!(faults, [FaultTag::ExpectedExactToken], "{faults:?}");
}
