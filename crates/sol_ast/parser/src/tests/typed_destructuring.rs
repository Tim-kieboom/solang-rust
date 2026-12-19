//! `Name(a, b) := value` is a typed destructure (todo in `DeclareKind`). Until it is implemented it must
//! be a fault: it is not a variable called `Name` with the tuple type `(a, b)`.

use super::file::{faults_of, ok};

#[test]
fn a_typed_destructure_is_a_fault_until_it_is_implemented() {
    let faults = faults_of("f() {\n Wrapper(inner) := wrapped\n}");
    assert!(!faults.is_empty(), "parsed without a fault");
}

#[test]
fn a_typed_destructure_with_several_fields_is_a_fault() {
    let faults = faults_of("f() {\n Pair(left, right) := value\n}");
    assert!(!faults.is_empty(), "parsed without a fault");
}

#[test]
fn a_variable_with_a_tuple_type_still_parses() {
    // lowercase name: a declare with a tuple type (GRAMMAR 1910)
    assert_eq!(
        ok("f() {\n pair (int, int) := value\n}"),
        "f() none {\n    pair (int, int) := value\n}"
    );
}
