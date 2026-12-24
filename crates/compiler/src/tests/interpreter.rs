//! Running the MIR, end to end: the function `f` of the source is run and what it returns is compared. Every
//! test runs for both targets.

use interpreter::{Program, RunError, Value};
use mir::AssertKind::{DivideByZero, Overflow, ShiftOverflow};
use thir::Item;

use super::typeck_items::compiled_for;
use crate::{PointerWidth, Target};

const WIDTHS: [PointerWidth; 2] = [PointerWidth::Bits64, PointerWidth::Bits32];

fn run_for(pointer_width: PointerWidth, source: &str) -> Result<Value, RunError> {
    let target = Target {
        pointer_width,
        ..Target::default()
    };
    let (compiler, krate) = compiled_for(target, &[("<crate>/src/main.sol", source)]);
    assert!(compiler.faults().is_empty(), "{source}");
    let data = compiler.crate_data(krate).expect("compiled");
    let function = data
        .thir()
        .expect("typed")
        .items()
        .find_map(|(def, item)| match item {
            Item::Function(signature) if signature.name.as_str() == "f" => Some(def),
            _ => None,
        })
        .expect("a function `f`");
    let program = Program {
        mir: data.mir().expect("lowered"),
        layouts: data.layouts().expect("laid out"),
        target,
    };
    interpreter::run(program, function)
}

#[track_caller]
fn assert_run(source: &str, expected: Result<Value, RunError>) {
    for width in WIDTHS {
        assert_eq!(run_for(width, source), expected, "{width:?}\n{source}");
    }
}

#[track_caller]
fn returns(source: &str, value: Value) {
    assert_run(source, Ok(value));
}

#[track_caller]
fn panics(source: &str, kind: mir::AssertKind) {
    assert_run(source, Err(RunError::Panic(kind)));
}

#[test]
fn integers_are_computed_with() {
    returns("f() int => 1 + 2 * 3 - 4", Value::Int(3));
    returns("f() int => -7 / 2", Value::Int(-3));
    // `%` takes the sign of the dividend (5.33)
    returns("f() int => -7 % 2", Value::Int(-1));
    returns("f() int => 2 ** 10", Value::Int(1024));
    returns("f() u8 => 200u8 + 55u8", Value::Uint(255));
    returns("f() i8 => -128i8", Value::Int(-128));
    returns(
        "f() u128 => 340282366920938463463374607431768211455u128",
        Value::Uint(u128::MAX),
    );
    returns("f() int => (6 & 3) | (8 ^ 1)", Value::Int(11));
    returns("f() u8 => !5u8", Value::Uint(250));
    returns("f() int => 1 << 4", Value::Int(16));
}

#[test]
fn a_right_shift_keeps_the_sign_of_a_signed_number_only() {
    returns("f() i8 => -8i8 >> 1i8", Value::Int(-4));
    returns("f() u8 => 248u8 >> 1u8", Value::Uint(124));
}

#[test]
fn a_result_outside_the_type_panics() {
    panics("f() u8 => 200u8 + 56u8", Overflow);
    panics("f() uint => 1uint - 2uint", Overflow);
    panics("f() i8 => 100i8 * 2i8", Overflow);
    panics("f() i64 => 2i64 ** 63i64", Overflow);
    panics("f() i8 {\n    low := -128i8\n    -low\n}", Overflow);
    panics("f() i8 => -128i8 / -1i8", Overflow);
    panics("f() i8 => -128i8 % -1i8", Overflow);
    panics(
        "f() i128 {\n    low := -170141183460469231731687303715884105728i128\n    low - 1i128\n}",
        Overflow,
    );
}

#[test]
fn a_division_by_zero_and_a_shift_by_the_width_panic() {
    panics("f() int {\n    zero := 0\n    1 / zero\n}", DivideByZero);
    panics("f() u8 {\n    zero := 0u8\n    1u8 % zero\n}", DivideByZero);
    panics("f() u8 => 1u8 << 8u8", ShiftOverflow);
    panics("f() i32 => 1i32 >> -1i32", ShiftOverflow);
}

#[test]
fn int_is_as_wide_as_the_target_says() {
    let source = "f() int {\n    a := 2147483647\n    a + 1\n}";
    assert_eq!(
        run_for(PointerWidth::Bits32, source),
        Err(RunError::Panic(Overflow))
    );
    assert_eq!(
        run_for(PointerWidth::Bits64, source),
        Ok(Value::Int(2147483648))
    );
}

#[test]
fn floats_follow_ieee_754() {
    returns("f() f64 => 1.5 * 4.0 - 0.5", Value::Float(5.5));
    returns("f() f64 => 1.0 / 0.0", Value::Float(f64::INFINITY));
    returns(
        "f() f32 => 0.1f32 + 0.2f32",
        Value::Float(f64::from(0.1f32 + 0.2f32)),
    );
    returns(
        "f() bool {\n    nan := 0.0 / 0.0\n    nan != nan && !(nan < 1.0) && !(nan >= 1.0)\n}",
        Value::Bool(true),
    );
}

#[test]
fn bools_and_characters_are_compared() {
    returns("f() bool => 'a' < 'b' && 'x' == 'x'", Value::Bool(true));
    returns("f() bool => true != false", Value::Bool(true));
    returns("f() char => 'é'", Value::Char('é'));
    returns("f() {}", Value::None);
}

#[test]
fn a_short_circuit_does_not_run_its_right_side() {
    returns(
        "f() bool {\n    zero := 0\n    false && 1 / zero == 0\n}",
        Value::Bool(false),
    );
    returns(
        "f() bool {\n    zero := 0\n    true || 1 / zero == 0\n}",
        Value::Bool(true),
    );
}

#[test]
fn loops_and_jumps_run() {
    returns(
        "f() int {\n    mut sum := 0\n    mut i := 0\n    for i < 100 {\n        i += 1\n        if i % 2 == 0 { continue }\n        sum += i\n    }\n    sum\n}",
        Value::Int(2500),
    );
    returns(
        "f() int {\n    mut i := 0\n    for {\n        i += 1\n        if i * i > 50 { break i }\n    }\n}",
        Value::Int(8),
    );
}

#[test]
fn a_match_takes_the_first_arm_that_fits() {
    returns(
        "class(n int) int => match n {\n    0 => 10,\n    1 | 2 => 20,\n    3..=9 => 30,\n    x if x < 0 => 40,\n    x => x,\n}\nf() int => class(0) + class(2) + class(9) + class(-5) + class(100)",
        Value::Int(200),
    );
}

#[test]
fn a_function_calls_others_and_itself() {
    returns(
        "sub(a int, b int) int => a - b\nf() int => sub(10, 3)",
        Value::Int(7),
    );
    returns(
        "fib(n int) int => if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\nf() int => fib(20)",
        Value::Int(6765),
    );
    returns(
        "even(n u32) bool => if n == 0 { true } else { odd(n - 1) }\nodd(n u32) bool => if n == 0 { false } else { even(n - 1) }\nf() bool => even(1000)",
        Value::Bool(true),
    );
}

#[test]
fn endless_recursion_ends_the_run_and_not_the_compiler() {
    assert_run(
        "g(n int) int => g(n)\nf() int => g(0)",
        Err(RunError::StackOverflow),
    );
}

#[test]
fn a_negative_exponent_is_not_run() {
    // GRAMMAR does not say what it is (TODO.md)
    assert!(matches!(
        run_for(
            PointerWidth::Bits64,
            "f() int {\n    e := -1\n    2 ** e\n}"
        ),
        Err(RunError::NotSupported(_))
    ));
}
