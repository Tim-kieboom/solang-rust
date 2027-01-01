//! `Deref` and `DerefMut` (GRAMMAR 5.15): `*x`, and fields and methods reached through a type.

use super::{printing::prints, typeck_items::compiled};

const WRAPPED: &str = r#"struct Point(x int, y int)
Point::sum(&this) int => this.x + this.y
Point::shift(&mut this) {
    this.x += 1
}

struct Wrapper<T>(inner T)
Wrapper<T>::impl Deref {
    type Target := T
    deref(&this) &T => &this.inner
}
Wrapper<T>::impl DerefMut {
    derefMut(&mut this) &mut T => &mut this.inner
}
"#;

#[track_caller]
fn wrapped(main: &str, expected: &str) {
    prints(&format!("{WRAPPED}pub main() {{\n    {main}\n}}"), expected);
}

#[test]
fn a_star_reads_through_a_type() {
    wrapped(
        "number := Wrapper(inner: 4)\n    println(*number + 1)",
        "5\n",
    );
}

#[test]
fn fields_and_methods_are_reached_through_a_type() {
    wrapped(
        "point := Wrapper(inner: Point(x: 1, y: 2))\n    println(point.x)\n    println(point.sum())\n    twice := Wrapper(inner: Wrapper(inner: Point(x: 5, y: 5)))\n    println(twice.sum())",
        "1\n3\n10\n",
    );
}

#[test]
fn what_is_written_goes_through_deref_mut() {
    wrapped(
        "mut number := Wrapper(inner: 4)\n    *number = 9\n    *number += 1\n    println(*number)\n    mut point := Wrapper(inner: Point(x: 1, y: 2))\n    point.y = 7\n    point.shift()\n    println(point.sum())",
        "10\n9\n",
    );
}

#[test]
fn writing_needs_deref_mut_and_a_mutable_place() {
    let faults = |source: &str| {
        let (compiler, _) = compiled(source);
        compiler
            .faults()
            .iter()
            .map(|fault| fault.name())
            .collect::<Vec<_>>()
    };
    let read_only = "struct Fixed(inner int)\nFixed::impl Deref {\n    type Target := int\n    deref(&this) &int => &this.inner\n}\n";
    assert_eq!(
        faults(&format!(
            "{read_only}f() {{\n    mut fixed := Fixed(inner: 1)\n    *fixed = 2\n}}"
        )),
        ["AssignToImmutable"]
    );
    assert_eq!(
        faults(&format!(
            "{WRAPPED}f() {{\n    number := Wrapper(inner: 4)\n    *number = 9\n}}"
        )),
        ["AssignToImmutable"]
    );
}
