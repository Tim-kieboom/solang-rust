//! Closures, `Fn{ .. }` (GRAMMAR 3.2, 5.10, 5.25). Not yet one that is returned or kept in a field.

use borrowck::MoveFaultTag::{
    self, BorrowConflict, BorrowOutlivesValue, CalledTwice, UseAfterMove,
};
use interpreter::Value;
use typeck::TypeFaultTag::{
    self, AssignToImmutable, BoundNotMet, CannotInfer, LossyCast, MismatchedTypes,
};

use super::{interpreter::returns, printing::prints, typeck_items::compiled};
use faults::Faultable;

use crate::CompileFault;

/// The faults of `source`, which typeck has.
#[track_caller]
fn type_faults(source: &str, expected: &[TypeFaultTag]) {
    let (compiler, _) = compiled(source);
    let found: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect();
    assert_eq!(found, expected, "{source}");
}

#[test]
fn a_closure_is_passed_where_a_bound_asks_for_one() {
    returns(
        "apply<F: Fn(int) int>(act F, v int) int => act(v)\nf() int => apply(Fn{x => x + 1}, 2)",
        Value::Int(3),
    );
    returns(
        "apply(act impl Fn(int, int) int) int => act(6, 7)\nf() int => apply(Fn{a, b => a * b})",
        Value::Int(42),
    );
    returns(
        "make(act impl Fn() int) int => act()\nf() int => make(Fn{=> 5})",
        Value::Int(5),
    );
}

#[test]
fn a_closure_without_a_name_for_its_parameter_takes_it() {
    returns(
        "apply(act impl Fn(int) int) int => act(20)\nf() int => apply(Fn{it * 2})",
        Value::Int(40),
    );
}

#[test]
fn a_closure_is_kept_in_a_local_and_called() {
    returns(
        "f() int {\n    double := Fn{a int => a * 2}\n    double(double(3))\n}",
        Value::Int(12),
    );
    // and passed on, more than once
    returns(
        "apply(act impl Fn(int) int) int => act(1)\nf() int {\n    next := Fn{a int => a + 1}\n    apply(next) + apply(next)\n}",
        Value::Int(4),
    );
}

#[test]
fn a_generic_passes_its_closure_on() {
    returns(
        "inner(act impl Fn(int) int) int => act(1)\nouter<F: Fn(int) int>(act F) int => act(2) + inner(act)\nf() int => outer(Fn{it * 10})",
        Value::Int(30),
    );
}

#[test]
fn the_result_of_a_closure_decides_a_type_parameter() {
    returns(
        "run<R>(act impl Fn() R) R => act()\nf() int => if run(Fn{=> true}) { run(Fn{=> 7}) } else { 0 }",
        Value::Int(7),
    );
    // and an argument before it decides what the closure takes
    returns(
        "with<T, R>(value T, act impl Fn(T) R) R => act(value)\nf() int => with(4, Fn{it + 1})",
        Value::Int(5),
    );
}

#[test]
fn a_return_in_a_closure_leaves_the_closure() {
    returns(
        "apply(act impl Fn(int) int) int => act(1) + 100\nf() int => apply(Fn{x => if x > 0 { return 2 }\n    3 })",
        Value::Int(102),
    );
}

#[test]
fn a_parameter_of_a_closure_needs_a_type() {
    type_faults("f() {\n    g := Fn{x => x}\n}", &[CannotInfer]);
}

#[test]
fn a_closure_has_to_be_what_the_bound_asks() {
    type_faults(
        "apply(act impl Fn(int) int) int => act(1)\nf() int => apply(3)",
        &[BoundNotMet],
    );
    type_faults(
        "apply(act impl Fn(int) int) int => act(1)\nf() int {\n    g := Fn{x bool => 1}\n    apply(g)\n}",
        &[BoundNotMet],
    );
    type_faults(
        "apply(act impl Fn(int) int) int => act(true)",
        &[MismatchedTypes],
    );
}

#[test]
fn a_closure_is_written_inside_a_closure_and_inside_a_generic() {
    returns(
        "apply(act impl Fn(int) int) int => act(1)\nf() int => apply(Fn{x => apply(Fn{it * 3}) + x})",
        Value::Int(4),
    );
    returns(
        "one<T>(value T) int {\n    pass := Fn{a int => a}\n    pass(1)\n}\nf() int => one(true) + one(2)",
        Value::Int(2),
    );
}

#[test]
fn a_closure_may_return_nothing_and_take_a_reference() {
    returns(
        "each(act impl Fn(int)) { act(1) }\nf() int {\n    each(Fn{x => {}})\n    3\n}",
        Value::Int(3),
    );
    returns(
        "read(act impl Fn(&int) int, value &int) int => act(value)\nf() int {\n    n := 7\n    read(Fn{it => *it}, &n)\n}",
        Value::Int(7),
    );
}

#[test]
fn a_method_takes_a_closure() {
    returns(
        "struct Cell(value int)\nCell::change(&this, act impl Fn(int) int) int => act(this.value)\nf() int => Cell(value: 4).change(Fn{it * 3})",
        Value::Int(12),
    );
}

/// The faults of `source`, of typeck or the borrow checker, by their kind.
#[track_caller]
fn borrow_faults(source: &str, expected: &[MoveFaultTag]) {
    let (compiler, _) = compiled(source);
    let found: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Move(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect();
    assert_eq!(found, expected, "{source}");
}

#[test]
fn a_captured_auto_clone_value_is_borrowed_too() {
    // 5.25, as in Rust: what is only read is borrowed, also when it is `AutoClone`
    borrow_faults(
        "f() int {\n    mut x := 1\n    g := Fn{=> x}\n    x = 2\n    g()\n}",
        &[BorrowConflict],
    );
    returns(
        "f() int {\n    mut x := 1\n    g := Fn{=> x}\n    n := g()\n    x = 2\n    n * 10 + x\n}",
        Value::Int(12),
    );
    returns(
        "apply(act impl Fn(int) int) int => act(1)\nf() int {\n    a := 10\n    b := 20\n    apply(Fn{it + a + b})\n}",
        Value::Int(31),
    );
}

#[test]
fn a_captured_struct_is_borrowed() {
    returns(
        "struct Point(x int, y int)\nf() int {\n    p := Point(x: 3, y: 4)\n    g := Fn{=> p.x * p.y}\n    g() + p.x\n}",
        Value::Int(15),
    );
}

#[test]
fn a_closure_in_a_closure_captures_from_further_out() {
    returns(
        "struct Point(x int)\nf() int {\n    n := 2\n    p := Point(x: 5)\n    g := Fn{=> {\n        h := Fn{=> n * p.x}\n        h()\n    }}\n    g()\n}",
        Value::Int(10),
    );
    // and a closure is captured as a value
    returns(
        "f() int {\n    n := 4\n    g := Fn{=> n}\n    h := Fn{=> g() + 1}\n    h()\n}",
        Value::Int(5),
    );
}

#[test]
fn what_a_closure_borrows_stays_borrowed_while_it_lives() {
    borrow_faults(
        "struct Point(x int)\nf() int {\n    mut p := Point(x: 1)\n    g := Fn{=> p.x}\n    p.x = 2\n    g()\n}",
        &[BorrowConflict],
    );
    // and is free again after its last use
    returns(
        "struct Point(x int)\nf() int {\n    mut p := Point(x: 1)\n    g := Fn{=> p.x}\n    n := g()\n    p.x = 2\n    n + p.x\n}",
        Value::Int(3),
    );
}

#[test]
fn what_a_closure_gives_back_of_a_capture_lives_no_longer_than_it() {
    borrow_faults(
        "struct Point(x int)\nrun<R>(act impl Fn() R) R => act()\nf() int {\n    mut p := Point(x: 1)\n    found := run(Fn{=> &p.x})\n    p.x = 2\n    *found\n}",
        &[BorrowConflict],
    );
    borrow_faults(
        "struct Point(x int)\nf() int {\n    mut p := Point(x: 1)\n    g := Fn{=> &p.x}\n    found := g()\n    p.x = 2\n    *found\n}",
        &[BorrowConflict],
    );
    // a reference to a captured number is one to the variable
    returns(
        "f() int {\n    n := 7\n    g := Fn{=> &n}\n    *g()\n}",
        Value::Int(7),
    );
    borrow_faults(
        "f() int {\n    mut n := 1\n    g := Fn{=> &n}\n    found := g()\n    n = 2\n    *found\n}",
        &[BorrowConflict],
    );
}

#[test]
fn a_closure_that_assigns_a_variable_borrows_it_mutably() {
    returns(
        "f() int {\n    mut n := 0\n    mut g := Fn{=> n += 1}\n    g()\n    g()\n    n\n}",
        Value::Int(2),
    );
    returns(
        "twice(mut act impl FnMut()) {\n    act()\n    act()\n}\nf() int {\n    mut n := 0\n    twice(Fn{=> n += 1})\n    n\n}",
        Value::Int(2),
    );
    // and one that calls a method that does
    returns(
        "struct Count(n int)\nCount::bump(&mut this) { this.n += 1 }\nf() int {\n    mut c := Count(n: 4)\n    mut g := Fn{=> c.bump()}\n    g()\n    c.n\n}",
        Value::Int(5),
    );
    // in a closure in a closure
    returns(
        "f() int {\n    mut n := 1\n    mut g := Fn{=> {\n        mut h := Fn{=> n *= 3}\n        h()\n    }}\n    g()\n    n\n}",
        Value::Int(3),
    );
}

#[test]
fn what_is_changed_has_to_be_mutable() {
    // as in Rust, the variable and the closure both
    type_faults(
        "f() {\n    n := 0\n    mut g := Fn{=> n += 1}\n    g()\n}",
        &[AssignToImmutable],
    );
    type_faults(
        "f() {\n    mut n := 0\n    g := Fn{=> n += 1}\n    g()\n}",
        &[AssignToImmutable],
    );
}

#[test]
fn what_a_closure_changes_is_its_own_while_it_lives() {
    borrow_faults(
        "f() int {\n    mut n := 0\n    mut g := Fn{=> n += 1}\n    seen := n\n    g()\n    seen\n}",
        &[BorrowConflict],
    );
}

#[test]
fn a_closure_that_moves_out_of_a_capture_is_called_once() {
    let take = "struct P(x int)\ntake(p P) int => p.x\n";
    returns(
        &format!("{take}f() int {{\n    p := P(x: 3)\n    g := Fn{{=> take(p)}}\n    g()\n}}"),
        Value::Int(3),
    );
    borrow_faults(
        &format!(
            "{take}f() int {{\n    p := P(x: 3)\n    g := Fn{{=> take(p)}}\n    g() + g()\n}}"
        ),
        &[CalledTwice],
    );
    // the variable went into the closure
    borrow_faults(
        &format!(
            "{take}f() int {{\n    p := P(x: 3)\n    g := Fn{{=> take(p)}}\n    g() + p.x\n}}"
        ),
        &[UseAfterMove],
    );
}

#[test]
fn a_bound_says_how_a_closure_may_be_called() {
    let take = "struct P(x int)\ntake(p P) int => p.x\n";
    returns(
        &format!(
            "{take}once(act impl FnOnce() int) int => act()\nf() int {{\n    p := P(x: 3)\n    once(Fn{{=> take(p)}})\n}}"
        ),
        Value::Int(3),
    );
    // what only reads or changes can also be called once
    returns(
        "once(act impl FnOnce() int) int => act()\nf() int {\n    a := 2\n    mut b := 3\n    once(Fn{=> a}) * once(Fn{=> {\n        b += 1\n        b\n    }})\n}",
        Value::Int(8),
    );
    borrow_faults(
        "twice(act impl FnOnce() int) int => act() + act()",
        &[CalledTwice],
    );
    type_faults(
        "run(act impl Fn()) {}\nf() {\n    mut n := 0\n    run(Fn{=> n += 1})\n}",
        &[BoundNotMet],
    );
    type_faults(
        &format!(
            "{take}run(mut act impl FnMut() int) int => act()\nf() int {{\n    p := P(x: 3)\n    run(Fn{{=> take(p)}})\n}}"
        ),
        &[BoundNotMet],
    );
    type_faults("run(act impl FnMut()) { act() }", &[AssignToImmutable]);
}

#[test]
fn a_move_closure_takes_what_it_captures() {
    // an `AutoClone` value is copied
    returns(
        "f() int {\n    mut x := 1\n    g := move Fn{=> x}\n    x = 2\n    g() * 10 + x\n}",
        Value::Int(12),
    );
    // and one that is changed is then the closure's own
    returns(
        "f() int {\n    mut n := 1\n    mut g := move Fn{=> {\n        n += 1\n        n\n    }}\n    g() * 10 + n\n}",
        Value::Int(21),
    );
    borrow_faults(
        "struct P(x int)\nf() int {\n    p := P(x: 3)\n    g := move Fn{=> p.x}\n    g() + p.x\n}",
        &[UseAfterMove],
    );
}

#[test]
fn what_a_closure_owns_is_dropped_with_it() {
    let bump = "struct Bump&(n &mut int)\nBump::impl Drop drop(&mut this) { *this.n += 1 }\ntake(value Bump&) {}\n";
    // when the closure goes away
    returns(
        &format!(
            "{bump}f() int {{\n    mut n := 0\n    {{\n        b := Bump(n: &mut n)\n        g := move Fn{{=> {{\n            seen := &b\n        }}}}\n        g()\n    }}\n    n\n}}"
        ),
        Value::Int(1),
    );
    // or by the body of one that is called once, and no second time
    returns(
        &format!(
            "{bump}f() int {{\n    mut n := 0\n    {{\n        b := Bump(n: &mut n)\n        g := Fn{{=> take(b)}}\n        g()\n    }}\n    n\n}}"
        ),
        Value::Int(1),
    );
    returns(
        &format!(
            "{bump}once(act impl FnOnce()) {{ act() }}\nf() int {{\n    mut n := 0\n    {{\n        b := Bump(n: &mut n)\n        once(move Fn{{=> {{\n            seen := &b\n        }}}})\n    }}\n    n\n}}"
        ),
        Value::Int(1),
    );
}

#[test]
fn a_function_name_is_a_value() {
    returns(
        "double(n int) int => n * 2\n\
         apply(act impl Fn(int) int, value int) int => act(value)\n\
         f() int {\n    twice := double\n    apply(double, 4) * 100 + twice(5)\n}",
        Value::Int(810),
    );
    returns(
        "add(a int, b int) int => a + b\n\
         f() int {\n    sum := add\n    sum(2, 3)\n}",
        Value::Int(5),
    );
}

#[test]
fn a_method_is_a_value_through_its_type() {
    returns(
        "struct Point(x int)\n\
         Point::read(&this) int => this.x\n\
         Point::from(x int) This => Point(x: x)\n\
         apply(act impl Fn(&Point) int, point &Point) int => act(point)\n\
         f() int {\n    make := Point.from\n    point := make(7)\n    apply(Point.read, &point)\n}",
        Value::Int(7),
    );
}

#[test]
fn a_generic_function_takes_its_types_from_the_bound() {
    returns(
        "same<T>(value T) T => value\n\
         apply<A, R>(act impl Fn(A) R, value A) R => act(value)\n\
         f() int => apply(same, 3)",
        Value::Int(3),
    );
}

#[test]
fn a_function_has_to_be_what_the_bound_asks() {
    type_faults(
        "double(n int) int => n * 2\n\
         apply(act impl Fn(int, int) int) int => act(1, 2)\n\
         f() int => apply(double)",
        &[BoundNotMet],
    );
}

#[test]
fn a_bare_type_is_its_cast_as_a_value() {
    returns(
        "apply(act impl Fn(u8) int, value u8) int => act(value)\nf() int => apply(int., 7)",
        Value::Int(7),
    );
    // with no argument where none is asked for, the default value
    returns(
        "struct Point(x int)\n\
         Point::This.() => This(x: 9)\n\
         make(act impl Fn() Point) int => act().x\n\
         f() int => make(Point.)",
        Value::Int(9),
    );
    returns(
        "struct Point(x int)\n\
         Point::This.(x int) => This(x: x)\n\
         make(act impl Fn(int) Point) int => act(4).x\n\
         f() int => make(Point.)",
        Value::Int(4),
    );
}

#[test]
fn a_cast_as_a_value_loses_nothing_either() {
    type_faults(
        "apply(act impl Fn(u64) u8) u8 => act(1u64)\nf() u8 => apply(u8.)",
        &[LossyCast],
    );
}

/// An iterator over 1, 2 and 3.
const UP: &str = "struct Up(n int)\n\
    Up::impl Iterator {\n    \
        type Item := int\n    \
        next(&mut this) ?int {\n        \
            if this.n == 3 { return None }\n        \
            this.n += 1\n        \
            Some(this.n)\n    \
        }\n\
    }\n";

#[test]
fn a_consumer_of_an_iterator_takes_a_closure() {
    for (body, value) in [
        ("Up(n: 0).fold(100, Fn{sum, it => sum + it})", 106),
        ("if Up(n: 0).any(Fn{it == 2}) { 1 } else { 0 }", 1),
        ("if Up(n: 0).all(Fn{it < 3}) { 1 } else { 0 }", 0),
        (
            "if Up(n: 0).position(Fn{it == 3}) is Some(at) { int.(u8.lossy(at)) } else { 9 }",
            2,
        ),
        ("int.(u8.lossy(Up(n: 0).count()))", 3),
    ] {
        returns(&format!("{UP}f() int => {body}"), Value::Int(value));
    }
}

#[test]
fn an_adaptor_is_lazy_and_is_an_iterator() {
    for (body, value) in [
        (
            "Up(n: 0).map(Fn{it * 10}).fold(0, Fn{sum, it => sum + it})",
            60,
        ),
        (
            "Up(n: 0).filter(Fn{*it != 2}).fold(0, Fn{sum, it => sum + it})",
            4,
        ),
    ] {
        returns(&format!("{UP}f() int => {body}"), Value::Int(value));
    }
    // nothing is taken until the next item is asked for
    returns(
        &format!(
            "{UP}f() int {{\n    mut calls := 0\n    {{\n        \
             mut mapped := Up(n: 0).map(Fn{{it => {{\n            calls += 1\n            it\n        }}}})\n        \
             mapped.next()\n    }}\n    calls\n}}"
        ),
        Value::Int(1),
    );
}

#[test]
fn what_a_bound_links_may_come_out_of_a_call() {
    // a result that is made of what the closure was given
    returns(
        "run<A, F: FnMut(A, int) A>(start A, mut step F) A {\n    mut result := start\n    result = step(result, 1)\n    result\n}\nf() int => run(1, Fn{a, b => a + b})",
        Value::Int(2),
    );
    // and one that the closure holds stays borrowed where the result goes
    borrow_faults(
        "run<A, F: FnMut(A) A>(start A, mut step F) A {\n    mut result := start\n    result = step(result)\n    result\n}\nf() int {\n    zero := 0\n    mut kept := &zero\n    {\n        inner := 1\n        kept = run(&zero, Fn{_ => &inner})\n    }\n    *kept\n}",
        &[BorrowOutlivesValue],
    );
}

#[test]
fn the_adaptors_go_over_the_items_of_an_array() {
    returns(
        "f() int {\n    list := [dyn]int.[1, 2, 3, 4]\n    low := 2\n    list.iter().filter(Fn{**it > low}).map(Fn{*it * 10}).fold(0, Fn{sum, it => sum + it})\n}",
        Value::Int(70),
    );
    // an adaptor borrows what it goes over
    borrow_faults(
        "f() {\n    mut list := [dyn]int.[1]\n    mut doubled := list.iter().map(Fn{*it * 2})\n    list.push(2)\n    next := doubled.next()\n}",
        &[BorrowConflict],
    );
}

/// 5.10: `return` inside a closure returns from the closure, whose body then says what it gives.
#[test]
fn return_leaves_the_closure() {
    prints(
        "pub main() {\n    capped := Fn{a int =>\n        if a > 10 {\n            return 10\n        }\n        a\n    }\n    println(capped(3))\n    println(capped(30))\n    println(0)\n}",
        "3\n10\n0\n",
    );
}

#[test]
fn a_closure_may_return_on_every_path() {
    prints(
        "pub main() {\n    sign := Fn{a int =>\n        if a < 0 {\n            return 1\n        } else {\n            return 2\n        }\n    }\n    println(sign(-5))\n    println(sign(5))\n}",
        "1\n2\n",
    );
    prints(
        "pub main() {\n    twice := Fn{a int => return a * 2}\n    println(twice(4))\n}",
        "8\n",
    );
}

#[test]
fn a_closure_returns_early_without_a_value() {
    prints(
        "pub main() {\n    say := Fn{a int =>\n        if a == 0 {\n            return\n        }\n        println(a)\n    }\n    say(0)\n    say(7)\n}",
        "7\n",
    );
}

#[test]
fn an_inner_closure_returns_to_the_outer_one() {
    prints(
        "pub main() {\n    outer := Fn{a int =>\n        inner := Fn{b int => return b + 1}\n        inner(a) * 10\n    }\n    println(outer(1))\n}",
        "20\n",
    );
}

#[test]
fn a_bound_says_what_a_closure_returns() {
    prints(
        "apply(step impl Fn(int) u8, value int) u8 => step(value)\npub main() {\n    println(apply(Fn{a =>\n        if a > 0 {\n            return 1\n        }\n        0\n    }, 5))\n}",
        "1\n",
    );
}

#[test]
fn a_captured_value_that_is_returned_is_moved() {
    prints(
        "run(step impl FnOnce() str) str => step()\npub main() {\n    name := \"sol\".copy\n    println(run(Fn{=> return name}))\n}",
        "sol\n",
    );
}

#[test]
fn what_a_closure_returns_agrees() {
    let (compiler, _) = compiled(
        "f() {\n    g := Fn{a int =>\n        if a > 0 {\n            return \"no\"\n        }\n        a\n    }\n}",
    );
    let faults: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(faults, ["MismatchedTypes"]);
}

#[test]
fn the_literal_beside_it_types_a_parameter() {
    prints(
        "pub main() {\n    x := Fn{it + 1}\n    println(x(4))\n    half := Fn{it / 2.0}\n    println(half(3.0) > 1.0)\n    same := Fn{it => it == 'a'}\n    println(same('a'))\n}",
        "5\ntrue\ntrue\n",
    );
}

#[test]
fn a_typed_parameter_types_the_one_beside_it() {
    prints(
        "pub main() {\n    add := Fn{a u8, b => a + b}\n    println(add(1, 2))\n}",
        "3\n",
    );
}

#[test]
fn a_parameter_that_the_body_does_not_decide_is_not_inferred() {
    type_faults("f() {\n    g := Fn{it}\n}", &[CannotInfer]);
    type_faults(
        "f() {\n    g := Fn{a, b => a}\n}",
        &[CannotInfer, CannotInfer],
    );
}

#[test]
fn this_is_captured_by_a_closure_in_a_method() {
    prints(
        "struct Counter(n int)\nCounter::{\n    next(&this) int {\n        step := Fn{=> this.n + 1}\n        step()\n    }\n}\npub main() {\n    println(Counter(n: 4).next())\n}",
        "5\n",
    );
}

#[test]
fn a_closure_changes_what_this_refers_to() {
    prints(
        "struct Counter(n int)\nCounter::{\n    twice(&mut this) {\n        mut bump := Fn{=> this.n += 1}\n        bump()\n        bump()\n    }\n}\npub main() {\n    mut c := Counter(n: 0)\n    c.twice()\n    println(c.n)\n}",
        "2\n",
    );
}

#[test]
fn a_closure_in_a_closure_reaches_this() {
    prints(
        "struct Counter(n int)\nCounter::{\n    get(&this) int => this.n\n    nested(&this) int {\n        outer := Fn{a int =>\n            inner := Fn{b int => this.get() + b}\n            inner(a)\n        }\n        outer(1)\n    }\n}\npub main() {\n    println(Counter(n: 4).nested())\n}",
        "5\n",
    );
}

#[test]
fn this_by_value_is_read_and_returned_by_a_closure() {
    prints(
        "struct Named(name str)\nNamed::{\n    size(mut this) uint {\n        this.name = \"ab\".copy\n        read := Fn{=> this.name.len()}\n        read()\n    }\n    take(this) str {\n        give := Fn{=> this.name}\n        give()\n    }\n}\npub main() {\n    println(Named(name: \"x\".copy).size())\n    println(Named(name: \"sol\".copy).take())\n}",
        "2\nsol\n",
    );
}

#[test]
fn a_closure_holds_this_borrowed() {
    let (compiler, _) = compiled(
        "struct Counter(n int)\nCounter::{\n    read(&mut this) int {\n        get := Fn{=> this.n}\n        this.n = 2\n        get()\n    }\n}",
    );
    let faults: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(faults, ["BorrowConflict"]);
}

#[test]
fn what_a_closure_puts_into_a_capture_outlives_it() {
    for source in [
        "f() {\n    mut xs := [dyn]&int.()\n    {\n        short := 2\n        mut put := Fn{=> xs.push(&short)}\n        put()\n    }\n    println(xs.len())\n}",
        "f() {\n    long := 1\n    mut last := &long\n    {\n        short := 2\n        mut put := Fn{=> last = &short}\n        put()\n    }\n    println(*last)\n}",
        "run(mut put impl FnMut()) { put() }\nf() {\n    mut xs := [dyn]&int.()\n    {\n        short := 2\n        run(Fn{=> xs.push(&short)})\n    }\n    println(xs.len())\n}",
        "f() {\n    mut xs := [dyn]&int.()\n    {\n        mut put := Fn{x => xs.push(x)}\n        short := 2\n        put(&short)\n    }\n    println(xs.len())\n}",
        "import std.cell.Cell\nf() {\n    long := 1\n    cell := Cell.(&long)\n    {\n        short := 2\n        put := Fn{=> cell.set(&short)}\n        put()\n    }\n    println(*cell.get())\n}",
    ] {
        borrow_faults(source, &[BorrowOutlivesValue]);
    }
}

#[test]
fn a_closure_that_keeps_no_reference_binds_nothing() {
    for source in [
        "f() {\n    mut total := 0\n    {\n        short := 2\n        mut add := Fn{=> total += short}\n        add()\n    }\n    println(total)\n}",
        "f() {\n    mut xs := [dyn]&int.()\n    {\n        short := 2\n        mut look := Fn{=> println(xs.len() + uint.(u32.lossy(short)))}\n        look()\n    }\n    println(xs.len())\n}",
        "f() {\n    long := 1\n    mut xs := [dyn]&int.()\n    {\n        mut put := Fn{=> xs.push(&long)}\n        put()\n    }\n    println(xs.len())\n}",
        "f() {\n    mut count := 0\n    {\n        mut add := Fn{x &int => count += *x}\n        short := 2\n        add(&short)\n    }\n    println(count)\n}",
    ] {
        borrow_faults(source, &[]);
    }
}
