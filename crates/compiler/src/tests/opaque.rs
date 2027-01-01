//! `impl Bound` as a return type (GRAMMAR 3): the function picks the type, and its caller has only the bounds.

use super::{printing::prints, typeck_items::compiled};

const SHAPES: &str = "trait Shape {\n    area(&this) int\n}\nstruct Square(side int)\nSquare::impl Shape {\n    area(&this) int => this.side * this.side\n}\n";

#[track_caller]
fn faults_of(source: &str, expected: &[&str]) {
    let source = format!("{SHAPES}{source}");
    let (compiler, _) = compiled(&source);
    let found: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(found, expected, "{source}");
}

#[test]
fn a_returned_impl_has_the_methods_of_its_bounds() {
    prints(
        &format!(
            "{SHAPES}make(side int) impl Shape => Square(side: side)\ntwice(side int) impl Shape {{\n    if side > 2 {{ return make(side) }}\n    make(side * 2)\n}}\npub main() {{\n    println(make(3).area())\n    shape := twice(2)\n    println(shape.area())\n    println(twice(5).area())\n}}"
        ),
        "9\n16\n25\n",
    );
}

#[test]
fn a_closure_is_returned() {
    prints(
        "adder(step int) impl Fn(int) int => move Fn{x => x + step}\ncounter() impl FnMut() int {\n    mut n := 0\n    move Fn{=> n += 1\n    n}\n}\npub main() {\n    add := adder(3)\n    println(add(4))\n    mut count := counter()\n    println(count())\n    println(count())\n}",
        "7\n1\n2\n",
    );
}

#[test]
fn an_iterator_is_returned() {
    prints(
        "struct Down(from int)\nDown::impl Iterator {\n    type Item := int\n    next(&mut this) ?int {\n        if this.from == 0 { return None }\n        this.from -= 1\n        Some(this.from + 1)\n    }\n}\ndown(from int) impl Iterator<Item = int> => Down(from: from)\npub main() {\n    mut total := 0\n    for n in down(4) { total += n }\n    println(total)\n}",
        "10\n",
    );
}

#[test]
fn a_generic_function_returns_an_impl_of_its_type() {
    prints(
        "first<T: Display>(value T) impl Display => value\npub main() {\n    println(first(4))\n    println(first(\"four\"))\n}",
        "4\nfour\n",
    );
}

#[test]
fn the_caller_has_only_the_bounds() {
    faults_of(
        "make() impl Shape => Square(side: 1)\nf() int => make().side",
        &["UnknownItem"],
    );
    faults_of(
        "make() impl Shape => Square(side: 1)\nf() {\n    square Square := make()\n}",
        &["MismatchedTypes"],
    );
}

#[test]
fn what_is_returned_has_the_bounds_and_is_one_type() {
    faults_of("make() impl Shape => 4", &["BoundNotMet"]);
    faults_of(
        "struct Dot(at int)\nDot::impl Shape {\n    area(&this) int => 0\n}\nmake(big bool) impl Shape {\n    if big { return Square(side: 9) }\n    Dot(at: 0)\n}",
        &["MismatchedTypes"],
    );
}

#[test]
fn a_method_returns_an_impl_and_what_it_owns_is_dropped() {
    prints(
        "struct Names(all [dyn]str)\nNames::shown(&this) impl Display => this.all.len()\nNames::first(this) impl Display {\n    mut all := this.all\n    all.remove(0)\n}\npub main() {\n    mut all := [dyn]str.()\n    all.push(\"sol\".copy)\n    all.push(\"gol\".copy)\n    names := Names(all: all)\n    println(names.shown())\n    println(names.first())\n}",
        "2\nsol\n",
    );
    prints(
        "same<T: Display>(value T) impl Display => value\nkeep<T: Display>(value T) impl Fn() none => move Fn{=> println(&value)}\npub main() {\n    println(same(\"owned\".copy))\n    say := keep(\"kept\".copy)\n    say()\n}",
        "owned\nkept\n",
    );
}

#[test]
fn what_a_returned_impl_borrows_outlives_it() {
    faults_of(
        "show(value &int) impl Display => value\nf() {\n    long := 1\n    mut shown := show(&long)\n    {\n        short := 2\n        shown = show(&short)\n    }\n    println(shown)\n}",
        &["BorrowOutlivesValue"],
    );
    faults_of(
        "make() impl Display {\n    local := 1\n    &local\n}",
        &["BorrowOutlivesValue"],
    );
    faults_of(
        "make() impl Shape => Square(side: 1)\ntake(shape impl Shape) {}\nf() {\n    shape := make()\n    take(shape)\n    take(shape)\n}",
        &["UseAfterMove"],
    );
}

#[test]
fn a_returned_closure_is_called_as_the_bound_promises() {
    faults_of(
        "once(value str) impl Fn() none => move Fn{=> drop(value)}",
        &["BoundNotMet"],
    );
    faults_of(
        "keep<T: Display>(value T) impl Fn() none => move Fn{=> println(value)}",
        &["BoundNotMet"],
    );
    faults_of(
        "wrong() impl Fn(int) int => Fn{x int => x > 0}",
        &["MismatchedTypes"],
    );
    prints(
        "measure() impl Fn(str) uint => Fn{text => text.len()}\npub main() {\n    println(measure()(\"four\".copy))\n}",
        "4\n",
    );
}
