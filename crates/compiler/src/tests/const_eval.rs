//! Compile-time evaluation of constants (GRAMMAR 5.13 and 5.29).

use super::{printing::prints, typeck_items::compiled};

/// The names of the faults of `source`, in order.
#[track_caller]
fn names(source: &str) -> Vec<&'static str> {
    let (compiler, _) = compiled(source);
    compiler.faults().iter().map(|fault| fault.name()).collect()
}

#[track_caller]
fn gives(source: &str, expected: &[&str]) {
    assert_eq!(names(source), expected, "{source}");
}

#[test]
fn a_constant_may_be_an_expression_of_other_constants() {
    prints(
        "const AREA := SIDE * SIDE\nconst SIDE := 2 + 3 * 4\nconst SMALL := AREA - 200 < 0\nconst LOW i8 := -100 - 28\npub main() {\n    println(AREA)\n    println(SMALL)\n    println(LOW)\n}",
        "196\ntrue\n-128\n",
    );
}

#[test]
fn a_const_function_runs_in_a_constant_and_at_run_time() {
    prints(
        "const factorial(n int) int {\n    mut all := 1\n    mut i := 1\n    for i <= n {\n        all *= i\n        i += 1\n    }\n    all\n}\nconst name(long bool) &'static str => if long { \"solang\" } else { \"sol\" }\nstruct Point(pub x int)\nPoint::{\n    const doubled(&this) int => this.x * 2\n}\nconst FIVE := factorial(5)\nconst NAME := name(false)\nconst ORIGIN := Point(x: factorial(3))\nconst TWICE := ORIGIN.doubled()\npub main() {\n    println(FIVE)\n    println(factorial(4))\n    println(NAME)\n    println(ORIGIN.x)\n    println(TWICE)\n}",
        "120\n24\nsol\n6\n12\n",
    );
}

#[test]
fn constants_that_need_each_other_are_a_cycle() {
    gives("const A u8 := B\nconst B u8 := A", &["ConstCycle"]);
    gives("const A := B + 1\nconst B := A", &["ConstCycle"]);
    gives("const A int := A", &["ConstCycle"]);
    gives("const f() int => A\nconst A int := f()", &["ConstCycle"]);
}

#[test]
fn what_overflows_or_divides_by_zero_in_a_constant_is_a_fault() {
    gives("const A u8 := 200 + 100", &["ConstOverflow"]);
    gives("const A := 1 / 0", &["ConstDivideByZero"]);
    gives("const A := 1 % 0", &["ConstDivideByZero"]);
}

#[test]
fn a_panic_in_a_constant_is_a_fault() {
    gives(
        "const f() int => panic(\"no\")\nconst A := f()",
        &["ConstPanic"],
    );
    gives(
        "const f(n int) int {\n    if n > 2 {\n        constPanic(\"too large\")\n    }\n    n\n}\nconst A := f(3)",
        &["ConstPanic"],
    );
}

#[test]
fn a_constant_that_fails_is_said_once() {
    gives(
        "const A := 1 / 0\nconst B := A + 1\nf() int => A + B",
        &["ConstDivideByZero"],
    );
}

#[test]
fn a_constant_that_does_not_end_runs_out_of_fuel() {
    let spin = "const spin() int {\n    mut i := 0\n    for i < 1000 {\n        i += 1\n    }\n    i\n}\nconst A := spin()";
    gives(spin, &[]);
    gives(
        &format!("#![constFuel(100)]\n{spin}"),
        &["ConstFuelExhausted"],
    );
}

#[test]
fn calls_in_a_constant_are_not_nested_deeper_than_256() {
    let down = "const down(n int) int => if n == 0 { 0 } else { down(n - 1) }\n";
    gives(&format!("{down}const A := down(100)"), &[]);
    gives(&format!("{down}const A := down(300)"), &["ConstDepth"]);
}

#[test]
fn const_code_calls_only_const_functions() {
    // GRAMMAR names no fault for it (a design question), so it is not built rather than guessed
    let not_const = ["NotYetSupported"];
    gives("one() int => 1\nconst A := one()", &not_const);
    gives("one() int => 1\nconst two() int => one() + 1", &not_const);
    gives(
        "extern \"C\" (\n    abs(n i32) i32\n)\nconst two() i32 => abs(-2i32)",
        &not_const,
    );
    gives("const one() int => 1\ntwo() int => one() + 1", &[]);
}

#[test]
fn a_panic_is_said_where_the_constant_is_used() {
    // GRAMMAR 5.29: the use, with the constant itself as a note
    let (compiler, _) = compiled("const A u8 := 200 + 100\nconst B := 1\nf() u8 => A");
    let lines: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| fault.span().start.line)
        .collect();
    assert_eq!(lines, [3]);
}

#[test]
fn a_const_function_loops_over_a_range_and_over_items() {
    prints(
        "const counted(end int) int {\n    mut all := 0\n    for i in 0..end {\n        all += i\n    }\n    for i in 0..=end {\n        all += i\n    }\n    all\n}\nconst added(numbers [&]int) int {\n    mut all := 0\n    for n in numbers {\n        all += *n\n    }\n    all\n}\nconst raised(mut numbers [3]int) int {\n    for n in &mut numbers {\n        *n += 1\n    }\n    mut all := 0\n    for n in &numbers {\n        all += *n\n    }\n    all\n}\nconst COUNTED := counted(4)\nconst ADDED := added(&[1, 2, 3])\nconst RAISED := raised([1, 2, 3])\npub main() {\n    println(COUNTED)\n    println(ADDED)\n    println(RAISED)\n    println(added(&[4, 5]))\n}",
        "16\n6\n9\n9\n",
    );
}

#[test]
fn a_loop_over_an_iterator_that_is_not_const_is_not_const_code() {
    gives(
        "struct Once(left bool)\nOnce::impl Iterator {\n    type Item := int\n    next(&mut this) ?int => None\n}\nconst ran() int {\n    mut all := 0\n    for n in Once(left: true) {\n        all += n\n    }\n    all\n}\npub main() {}",
        &["NotYetSupported"],
    );
}

#[test]
fn a_const_function_indexes_and_slices_a_slice() {
    prints(
        "const ends(numbers [&]int) int {\n    rest := &numbers[1..]\n    numbers[0] * 10 + rest[rest.len() - 1]\n}\nconst doubled(mut numbers [3]int) int {\n    slice := &mut numbers[0..2]\n    slice[1] *= 2\n    numbers[1]\n}\nconst ENDS := ends(&[1, 2, 3])\nconst DOUBLED := doubled([4, 5, 6])\npub main() {\n    println(ENDS)\n    println(DOUBLED)\n}",
        "13\n10\n",
    );
}

#[test]
fn a_const_function_reads_a_dyn_array_and_takes_it_as_a_slice() {
    prints(
        "struct Bag(items [dyn]int)\nBag::{\n    const items(&this) [&]int => &this.items\n}\nconst summed(bag &Bag) int {\n    mut all := bag.items[0]\n    for n in bag.items() {\n        all += *n\n    }\n    for n in &bag.items {\n        all += *n\n    }\n    all\n}\npub main() {\n    println(summed(&Bag(items: [dyn]int.[1, 2])))\n}",
        "7\n",
    );
}
