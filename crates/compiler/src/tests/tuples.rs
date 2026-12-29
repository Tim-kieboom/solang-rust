use typeck::TypeFaultTag;

use super::{printing::prints, typeck_bodies::assert_faults};

#[test]
fn a_tuple_is_built_and_read_by_position() {
    prints(
        "pair(a int) (int, &'static str) => (a, \"x\")
pub main() {
    t := pair(1)
    println(f\"{t.0} {t.1}\")
    one := (5,)
    nested := ((1, 2), 3)
    println(f\"{one.0} {(nested.0).1}\")
}",
        "1 x\n5 2\n",
    );
}

#[test]
fn a_tuple_is_taken_apart() {
    prints(
        "pair() (u8, u8) => (1, 2)
pub main() {
    (left, right) := pair()
    ((a, _), mut c) := ((3, 4), 5)
    c += 1
    println(f\"{left} {right} {a} {c}\")
}",
        "1 2 3 6\n",
    );
}

#[test]
fn a_tuple_drops_what_it_holds() {
    prints(
        "struct Noisy(n int)::{ impl Drop drop(&mut this) { println(f\"drop {this.n}\") } }
pub main() {
    {
        (first, _) := (Noisy(n: 1), Noisy(n: 2))
        println(f\"have {first.n}\")
    }
    t := (Noisy(n: 3), [dyn]int.[1])
    println(\"end\")
}",
        "have 1\ndrop 1\ndrop 2\nend\ndrop 3\n",
    );
}

#[test]
fn tuples_are_compared_and_debugged() {
    prints(
        "pub main() {
    a := (1, true)
    same := a == (1, true)
    differs := a != (2, true)
    numbers := (1, 2) == (1, 3)
    println(f\"{same} {differs} {numbers}\")
    b := (1, \"x\")
    println(f\"{b:?} {(1,):?}\")
}",
        "true true false\n(1, \"x\") (1,)\n",
    );
}

#[test]
fn a_tuple_is_matched() {
    prints(
        "name(a u8, b bool) &'static str => match (a, b) {
    (0, _) => \"zero\",
    (_, true) => \"yes\",
    (_, false) => \"no\",
}
pub main() {
    println(f\"{name(0, true)} {name(1, true)} {name(1, false)}\")
}",
        "zero yes no\n",
    );
}

#[test]
fn a_tuple_that_does_not_fit_is_a_fault() {
    assert_faults(
        "f() (int, int) => (1, true)",
        &[TypeFaultTag::MismatchedTypes],
    );
    assert_faults("f(t (int, int)) int => t.2", &[TypeFaultTag::UnknownItem]);
    assert_faults(
        "f(t (int, int)) { (a, b, c) := t }",
        &[TypeFaultTag::MismatchedTypes],
    );
    assert_faults(
        "f(t (bool, bool)) int => match t {\n    (true, _) => 1,\n    (_, true) => 2,\n}",
        &[TypeFaultTag::NonExhaustiveMatch],
    );
}

/// `assertEq` of `std` is `todo()` still, so it is only typed.
#[test]
fn a_tuple_can_be_asserted() {
    assert_faults("f(a int) { assertEq((a, 2), (1, 2)) }", &[]);
}
