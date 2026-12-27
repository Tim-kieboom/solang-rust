//! The compile-time statements `const if`, `const for`, `const match` and `const { }` (GRAMMAR 5.13).

use super::{printing::prints, typeck_items::compiled};

#[track_caller]
pub(super) fn gives(source: &str, expected: &[&str]) {
    let (compiler, _) = compiled(source);
    let names: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(names, expected, "{source}");
}

#[test]
fn a_const_if_keeps_the_branch_that_is_taken() {
    prints(
        "const BIG := true\nconst size() int => 3\npub main() {\n    const if BIG {\n        println(1)\n    } else {\n        println(2)\n    }\n    x := const if size() > 5 { 10 } else if size() > 2 { 20 } else { 30 }\n    println(x)\n    const if !BIG { println(3) }\n}",
        "1\n20\n",
    );
}

#[test]
fn the_branch_that_is_not_taken_is_not_type_checked() {
    gives("f() int => const if true { 1 } else { \"no\" + 1 }", &[]);
    gives("f() { const if false { x int := true } }", &[]);
    gives(
        "f() { const if true { x int := true } }",
        &["MismatchedTypes"],
    );
    // names are resolved in both
    gives("f() { const if false { nope() } }", &["UnknownName"]);
}

#[test]
fn a_const_match_keeps_the_arm_that_matches() {
    prints(
        "const KIND := 2\nconst NAME &str := \"b\"\npub main() {\n    const match KIND {\n        1 => println(10),\n        2 | 3 => println(20),\n        _ => println(30),\n    }\n    x := const match NAME { \"a\" => 1, \"b\" => 2, _ => 3 }\n    println(x)\n    y := const match KIND + 5 { n => n * 2 }\n    println(y)\n}",
        "20\n2\n14\n",
    );
    gives("f() int => const match 1 { 1 => 2, _ => \"no\" + 1 }", &[]);
    gives("f() { const match 5 { 1 => {} } }", &["NonExhaustiveMatch"]);
    gives(
        "f() { const match 5 { true => {}, _ => {} } }",
        &["MismatchedTypes"],
    );
}

#[test]
fn a_const_block_is_worked_out_when_it_is_compiled() {
    prints(
        "const factorial(n int) int => if n < 2 { 1 } else { n * factorial(n - 1) }\npub main() {\n    x := const { factorial(5) }\n    println(x)\n    println(const {\n        mut sum := 0\n        mut i := 0\n        for i < 4 {\n            sum += i\n            i += 1\n        }\n        sum\n    })\n}",
        "120\n6\n",
    );
    gives("f() u8 => const { 200u8 + 100u8 }", &["ConstOverflow"]);
    gives("f() int => const { 1 / 0 }", &["ConstDivideByZero"]);
}

#[test]
fn a_const_for_is_unrolled() {
    prints(
        "const N uint := 3\npub main() {\n    mut sum uint := 0\n    const for i in 0..N {\n        double := i * 2\n        sum += double\n    }\n    println(sum)\n    const for i in 1..=3 {\n        const if i == 2 {\n            println(20)\n        } else {\n            println(i)\n        }\n    }\n    const for _ in 0..0 { println(99) }\n}",
        "6\n1\n20\n3\n",
    );
    // each copy is checked with its own value
    gives(
        "f() { const for i in 0..2 { const if i == 1 { x int := true } } }",
        &["MismatchedTypes"],
    );
}

#[test]
fn a_local_const_is_a_compile_time_value() {
    prints(
        "pub main() {\n    const N := 2\n    const M := N * 3\n    const if M > 5 { println(M) }\n}",
        "6\n",
    );
}

#[test]
fn what_is_known_only_when_it_runs_is_not_a_compile_time_value() {
    gives("f(x bool) { const if x {} }", &["NotYetSupported"]);
    gives(
        "f() { n := 2\n const for i in 0..n {} }",
        &["NotYetSupported"],
    );
    gives(
        "one() int => 1\nf() int => const { one() }",
        &["NotYetSupported"],
    );
}

#[test]
fn a_const_statement_on_a_type_parameter_is_not_built() {
    gives(
        "import std.mem.sizeOf\nf<T>() { const if sizeOf<T>() > 4 {} }",
        &["NotYetSupported"],
    );
}

#[test]
fn const_panic_stops_the_compilation_where_it_is_kept() {
    gives("f() { constPanic(\"no\") }", &["ConstPanic"]);
    gives("f() { const if false { constPanic(\"no\") } }", &[]);
    gives(
        "f() { const if true { constPanic(\"no\") } }",
        &["ConstPanic"],
    );
    gives(
        "f() { const for i in 0..3 { const if i == 5 { constPanic(\"no\") } } }",
        &[],
    );
    // in a `const` function it is what a run of it does
    gives(
        "const positive(n int) int => if n > 0 { n } else { constPanic(\"no\") }\nconst A := positive(1)",
        &[],
    );
}

#[test]
fn a_const_statement_needs_a_value_that_does_not_need_itself() {
    gives("const f() int => const { f() + 1 }", &["ConstCycle"]);
}

#[test]
fn a_const_for_is_not_a_loop_to_jump_in() {
    gives(
        "f() { for { const for i in 0..2 { break } } }",
        &["NotYetSupported"],
    );
    gives(
        "f() { for { const for i in 0..2 { continue } } }",
        &["NotYetSupported"],
    );
    // a loop inside it is one
    gives("f() { const for i in 0..2 { for { break } } }", &[]);
}

#[test]
fn the_variable_of_a_const_for_is_not_assigned() {
    gives(
        "f() { const for i in 0..2 { i = 5 } }",
        &["AssignToImmutable"],
    );
}

#[test]
fn what_is_worked_out_may_itself_be_expanded() {
    prints(
        "const PICKED := const if 1 > 0 { 2 } else { 3 }\nconst count() uint => const if PICKED == 2 { 3 } else { 4 }\nf(a &[count()]u8) &[3]u8 => a\npub main() {\n    println(PICKED)\n    println(const { count() + 1 })\n    for const if true { false } else { true } {}\n}",
        "2\n4\n",
    );
}

#[test]
fn a_const_for_of_too_many_rounds_is_not_unrolled() {
    gives("f() { const for i in 0..5000 {} }", &["NotYetSupported"]);
}

#[test]
fn a_mistake_in_an_unrolled_body_is_one_fault() {
    gives(
        "struct S(a u8)\nf(s S) { const for i in 0..3 { t := s } }",
        &["UseAfterMove"],
    );
    gives(
        "f() { const for i in 0..3 { x int := true } }",
        &["MismatchedTypes"],
    );
}
