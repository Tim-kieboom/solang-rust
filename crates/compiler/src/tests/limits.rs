//! Limited loops, `for <head> limit N { } else { }` (GRAMMAR 5.5, O153).

use faults::{FaultMode, Faultable};
use interpreter::Value;
use lowering::LowerFaultTag::{
    self, BreakOutsideLoop, BreakValueWithHead, ContinueInLimitElse, UnknownName, ZeroLimit,
};

use super::{interpreter::returns, lower::assert_faults, typeck_items::compiled};
use crate::CompileFault;

/// The warnings of `source`, which has no error.
fn warnings(source: &str) -> Vec<LowerFaultTag> {
    let (compiler, _) = compiled(source);
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Lower(fault) if fault.mode == FaultMode::Warning => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect()
}

#[test]
fn the_body_runs_at_most_as_often_as_the_limit_says() {
    let counted = |head: &str, limit: &str| {
        format!(
            "f() int {{\n    mut rounds := 0\n    mut over := 0\n    for {head} limit {limit} {{\n        rounds += 1\n    }} else {{\n        over = 100\n    }}\n    rounds + over\n}}"
        )
    };
    returns(&counted("rounds < 10", "3"), Value::Int(103));
    // a loop that needs exactly as many rounds ends as any other
    returns(&counted("rounds < 3", "3"), Value::Int(3));
    returns(&counted("rounds < 2", "3"), Value::Int(2));
    // with none, `else` runs when there is anything to do
    returns(&counted("rounds < 1", "0"), Value::Int(100));
    returns(&counted("rounds < 0", "0"), Value::Int(0));
}

#[test]
fn the_limit_is_worked_out_once_and_every_round_counts() {
    returns(
        "f() int {\n    mut most := 2uint\n    mut rounds := 0\n    for rounds < 10 limit most {\n        most += 1\n        rounds += 1\n        continue\n    } else {}\n    rounds\n}",
        Value::Int(2),
    );
}

#[test]
fn the_endless_loop_gives_the_value_of_its_break_or_of_its_else() {
    let find = |wanted: u8| {
        format!(
            "f() int {{\n    mut i := 0\n    for limit 5 {{\n        i += 1\n        if i == {wanted} {{\n            break i * 10\n        }}\n    }} else {{\n        -1\n    }}\n}}"
        )
    };
    returns(&find(3), Value::Int(30));
    returns(&find(9), Value::Int(-1));
    returns(
        "f() int {\n    for limit 2 {\n    } else {\n        return 7\n    }\n}",
        Value::Int(7),
    );
}

#[test]
fn the_else_is_outside_the_loop() {
    returns(
        "f() int {\n    mut outer := 0\n    for outer < 10 {\n        outer += 1\n        for true limit 1 {} else {\n            break\n        }\n    }\n    outer\n}",
        Value::Int(1),
    );
    assert_faults("f() { for limit 1 {} else { break } }", &[BreakOutsideLoop]);
    assert_eq!(
        warnings("f() { for { for true limit 1 {} else { continue } } }"),
        [ContinueInLimitElse]
    );
}

#[test]
fn only_the_endless_loop_gives_a_value() {
    assert_faults("f() { for true { break 1 } }", &[BreakValueWithHead]);
    assert_faults(
        "f() { for true limit 9 { break 1 } else {} }",
        &[BreakValueWithHead],
    );
    assert_faults(
        "f() { 'a: for true { for { break 'a 1 } } }",
        &[BreakValueWithHead],
    );
    assert_faults("f() { for { break 1 } }", &[]);
}

#[test]
fn a_limit_of_nothing_is_a_warning() {
    assert_eq!(warnings("f() { for true limit 0 {} else {} }"), [ZeroLimit]);
}

#[test]
fn only_a_loop_over_items_binds_it_in_the_else() {
    assert_faults(
        "f(xs [dyn]int) { for x in xs limit 3 {} else { y := it } }",
        &[],
    );
    assert_faults(
        "f() { for true limit 3 {} else { y := it } }",
        &[UnknownName],
    );
}

#[test]
fn a_limit_is_a_uint_and_the_else_of_a_loop_with_a_head_gives_nothing() {
    let typed = |source: &str| {
        let (compiler, _) = compiled(source);
        compiler.faults().len()
    };
    assert_eq!(typed("f(n uint) { for true limit n {} else {} }"), 0);
    assert_eq!(typed("f(n int) { for true limit n {} else {} }"), 1);
    assert_eq!(typed("f() { for true limit 1 {} else { 5 } }"), 1);
    assert_eq!(typed("f() int => for limit 1 { break 2 } else { true }"), 1);
}

#[test]
fn a_warning_does_not_stop_the_later_checks() {
    let source = "f() {\n    mut x := 1\n    a := &x\n    x = 2\n    println(*a)\n    for true limit 0 {} else {}\n}";
    let (compiler, _) = compiled(source);

    let found: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Lower(fault) => fault.mode,
            CompileFault::Move(fault) => fault.mode,
            other => panic!("{other:?}"),
        })
        .collect();

    assert_eq!(found, [FaultMode::Warning, FaultMode::Error]);
}

#[test]
fn a_limit_of_a_constant_that_is_zero_is_a_warning() {
    let looped = |items: &str, body: &str, limit: &str| {
        format!("{items}f() {{ {body}for true limit {limit} {{}} else {{}} }}")
    };
    let names = |source: String| {
        let (compiler, _) = super::typeck_items::compiled(&source);
        let names: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
        names
    };
    let associated =
        "trait T { const N uint }\nstruct S(x u8)\nS::impl T { const N uint => 1 - 1 }\n";
    for source in [
        looped("const NONE uint := 0\n", "", "NONE"),
        looped("const NONE uint := 2 - 2\n", "", "NONE"),
        looped(associated, "", "S.N"),
        looped("", "const NONE uint := 0\n    ", "NONE"),
    ] {
        assert_eq!(names(source.clone()), ["ZeroLimit"], "{source}");
    }
    for source in [
        looped("const SOME uint := 1\n", "", "SOME"),
        looped("", "const SOME uint := 1\n    ", "SOME"),
        // not a constant
        looped("", "zero uint := 0\n    ", "zero"),
    ] {
        assert!(names(source.clone()).is_empty(), "{source}");
    }
}
