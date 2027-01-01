//! Running the MIR, end to end: the function `f` of the source is run and what it returns is compared. Every
//! test runs for both targets.

use ast::CrateId;
use faults::Faultable;
use interpreter::{Program, RunError, Value};
use lowering::LowerFaultTag;
use mir::AssertKind::{DivideByZero, Overflow, ShiftOverflow};
use thir::Item;
use typeck::TypeFaultTag;

use super::differential::run_main;
use super::typeck_items::compiled_for;
use crate::{CompileFault, Compiler, DriverFaultTag, MemoryFileSystem, Mode, PointerWidth, Target};

const WIDTHS: [PointerWidth; 2] = [PointerWidth::Bits64, PointerWidth::Bits32];

pub(super) fn run_for(pointer_width: PointerWidth, source: &str) -> Result<Value, RunError> {
    let target = Target {
        pointer_width,
        ..Target::default()
    };
    let (compiler, krate) = compiled_for(target, &[(super::root_file(source), source)]);
    // a warning is no reason not to run
    let errors = compiler
        .faults()
        .iter()
        .filter(|fault| fault.mode() == faults::FaultMode::Error)
        .count();
    assert_eq!(errors, 0, "{source}");
    run_f(&compiler, krate, target)
}

/// Runs the function `f` of `krate`, which may call into every other crate.
pub(super) fn run_f(
    compiler: &Compiler,
    krate: CrateId,
    target: Target,
) -> Result<Value, RunError> {
    let data = compiler.crate_data(krate).expect("compiled");
    let function = data
        .thir()
        .items()
        .find_map(|(def, item)| match item {
            Item::Function(signature) if signature.name.as_str() == "f" => Some(def),
            _ => None,
        })
        .expect("a function `f`");
    let sources: Vec<_> = compiler
        .crate_datas()
        .values()
        .map(|data| mono::Source {
            mir: data.mir(),
            thir: data.thir(),
        })
        .collect();
    let program = mono::monomorphize(
        &sources,
        compiler.crates(),
        mir::FunctionRef::plain(function),
        None,
        compiler.standard_items(),
    )
    .expect("monomorphized");
    let (layouts, faults) =
        layout::lay_out_types(&program, program.types(), compiler.crates(), target);
    assert!(faults.is_empty(), "{faults:?}");
    let program = Program {
        program: &program,
        layouts: &layouts,
        target,
        step_limit: interpreter::STEP_LIMIT,
        test_backends: false,
    };
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let result = interpreter::run(program, &mut output, &mut errors).map(|finished| finished.value);
    #[cfg(feature = "llvm")]
    {
        let program = llvm::Program {
            program: program.program,
            layouts: program.layouts,
            crates: compiler.crates(),
            target,
            show_result: true,
        };
        // the executable writes what `f` returns after what the program wrote itself
        if let Ok(value) = &result {
            output.extend(super::differential::native::bytes(value, &program));
        }
        let ended = result.as_ref().map(|_| ()).map_err(Clone::clone);
        super::differential::native::same(program, ended, &output, &errors);
    }
    result
}

#[track_caller]
pub(super) fn assert_run(source: &str, expected: Result<Value, RunError>) {
    for width in WIDTHS {
        assert_eq!(run_for(width, source), expected, "{width:?}\n{source}");
    }
}

#[track_caller]
pub(super) fn returns(source: &str, value: Value) {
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

fn text(value: &str) -> Value {
    Value::Str(value.into())
}

#[test]
fn a_struct_holds_each_field_at_its_offset() {
    // the fields are reordered by alignment, so their offsets are not those of the order written
    let source = "struct Mixed(a u8, b int, c bool, d u16)\nf() int {\n    m := Mixed(a: 1u8, b: 20, c: true, d: 300u16)\n    if m.c && m.a == 1u8 && m.d == 300u16 { m.b } else { 0 }\n}";
    returns(source, Value::Int(20));
    returns(
        "struct Inner(x u8, y i64)\nstruct Outer(a bool, inner Inner, z u8)\nf() i64 {\n    o := Outer(a: true, inner: Inner(x: 2u8, y: 40i64), z: 3u8)\n    if o.z == 3u8 && o.inner.x == 2u8 { o.inner.y } else { 0i64 }\n}",
        Value::Int(40),
    );
}

#[test]
fn a_struct_is_copied_with_all_its_fields() {
    returns(
        "struct Point(x int, y int)::{ impl AutoClone {} }\nf() int {\n    a := Point(x: 1, y: 2)\n    mut b := a\n    b.x = 10\n    a.x * 100 + b.x * 10 + b.y\n}",
        Value::Int(202),
    );
    returns(
        "struct Point(x int, y int)::{ impl AutoClone {} }\nchange(mut p Point) int {\n    p.x += 5\n    p.x\n}\nf() int {\n    p := Point(x: 1, y: 2)\n    q := change(p)\n    p.x * 10 + q\n}",
        Value::Int(16),
    );
}

#[test]
fn a_struct_literal_reads_every_field_before_it_writes() {
    returns(
        "struct Point(x int, y int)\nf() int {\n    mut p := Point(x: 1, y: 2)\n    p = Point(x: p.y, y: p.x)\n    p.x * 10 + p.y\n}",
        Value::Int(21),
    );
}

#[test]
fn a_struct_takes_defaults_and_an_update() {
    returns(
        "struct Point(x int = 3, y int = 4, z int)\nf() int {\n    a := Point(z: 5, ..)\n    b := Point(y: 7, ..a)\n    b.x * 100 + b.y * 10 + b.z\n}",
        Value::Int(375),
    );
}

#[test]
fn a_struct_is_returned_by_a_function() {
    returns(
        "struct Point(x int, y int)\nmake(a int) Point => Point(x: a, y: a + 1)\nf() int {\n    p := make(4)\n    p.x * 10 + p.y\n}",
        Value::Int(45),
    );
}

#[test]
fn a_reference_reads_and_writes_what_it_points_at() {
    returns(
        "f() int {\n    mut a := 1\n    r := &mut a\n    *r = 5\n    *r + a\n}",
        Value::Int(10),
    );
    returns(
        "add(to &mut int, n int) { *to += n }\nf() int {\n    mut a := 1\n    add(&mut a, 2)\n    add(&mut a, 3)\n    a\n}",
        Value::Int(6),
    );
    returns(
        "f() int {\n    a := 7\n    r := &a\n    rr := &r\n    *(*rr)\n}",
        Value::Int(7),
    );
}

#[test]
fn a_field_is_read_and_written_through_a_reference() {
    returns(
        "struct Point(x int, y u8)\nmove(p &mut Point) { p.x += 2 }\nf() int {\n    mut p := Point(x: 1, y: 9u8)\n    move(&mut p)\n    r := &p\n    r.x\n}",
        Value::Int(3),
    );
    returns(
        "struct Holder&(value &mut int)\nf() int {\n    mut a := 1\n    h := Holder(value: &mut a)\n    *h.value = 8\n    a\n}",
        Value::Int(8),
    );
}

#[test]
fn a_method_takes_its_receiver_by_value_or_reference() {
    returns(
        "struct Counter(count int)\nCounter::get(&this) int => this.count\nCounter::bump(&mut this, by int = 1) { this.count += by }\nCounter::taken(this) int => this.count\nf() int {\n    mut c := Counter(count: 0)\n    c.bump()\n    c.bump(by: 10)\n    c.get() * 100 + c.taken()\n}",
        Value::Int(1111),
    );
}

#[test]
fn a_string_literal_is_a_pointer_to_its_bytes_and_a_length() {
    returns("f() &'static str => \"héllo\"", text("héllo"));
    returns("f() &'static str => \"\"", text(""));
    returns(
        "pick(first bool, a &str, b &str) &str => if first { a } else { b }\nf() &'static str => pick(false, \"one\", \"two\")",
        text("two"),
    );
    returns(
        "struct Named&(id u8, name &str)\nf() &'static str {\n    n := Named(id: 1u8, name: \"sol\")\n    r := &n\n    r.name\n}",
        text("sol"),
    );
    returns(
        "f() &'static str {\n    mut s := \"a\"\n    mut i := 0\n    for i < 3 {\n        s = \"again\"\n        i += 1\n    }\n    s\n}",
        text("again"),
    );
}

#[test]
fn a_whole_struct_is_not_a_result() {
    assert!(matches!(
        run_for(
            PointerWidth::Bits64,
            "struct Point(x int)\nf() Point => Point(x: 1)"
        ),
        Err(RunError::NotSupported(_))
    ));
}

#[test]
fn an_operator_reads_through_a_reference() {
    returns(
        "add(a &u8, b &u8) u8 => a + b\nf() u8 {\n    x := 3u8\n    add(&x, &x)\n}",
        Value::Uint(6),
    );
    panics(
        "next(a &u8) u8 => a + 1\nf() u8 {\n    x := 255u8\n    next(&x)\n}",
        Overflow,
    );
}

/// A crate `app` with the source `source`, over a `std` that has `functions` in its package `std.math` and
/// re-exports `names` from it in the prelude. The real `std` has nearly nothing that can run yet.
fn with_standard(
    target: Target,
    functions: &str,
    names: &str,
    source: &str,
) -> (Compiler, CrateId) {
    let mut standard = MemoryFileSystem::new();
    standard.file("<std>/src/lib.sol", "");
    standard.file(
        "<std>/src/prelude/prelude.sol",
        format!("pub import crate.math.{{{names}}}"),
    );
    standard.file("<std>/src/math/math.sol", functions);
    let mut app = MemoryFileSystem::new();
    app.file(super::root_file(source), source);

    let mut compiler = Compiler::new(Mode::Normal).with_target(target);
    compiler
        .compile_crate_with("std", "<std>", &standard)
        .expect("std compiles");
    let krate = compiler
        .compile_crate_with("app", "<crate>", &app)
        .expect("compiles");
    (compiler, krate)
}

#[test]
fn a_function_of_std_is_run() {
    for pointer_width in WIDTHS {
        let target = Target {
            pointer_width,
            ..Target::default()
        };
        let (compiler, krate) = with_standard(
            target,
            "pub double(n int) int => n * 2\npub twice(n int) int => double(double(n))",
            "double, twice",
            "f() int => twice(5) + double(1)",
        );

        assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
        assert_eq!(run_f(&compiler, krate, target), Ok(Value::Int(22)));
    }
}

#[test]
fn a_struct_and_a_method_of_std_are_used_across_the_crates() {
    let target = Target::default();
    let (compiler, krate) = with_standard(
        target,
        "pub struct Pair(pub left u8, pub right int)\npub pair(n int) Pair => Pair(left: 1u8, right: n)\npub Pair::sum(&this) int => if this.left == 1u8 { this.right } else { 0 }",
        "Pair, pair",
        "f() int {\n    p := pair(41)\n    p.sum() + p.right\n}",
    );

    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
    assert_eq!(run_f(&compiler, krate, target), Ok(Value::Int(82)));
}

#[test]
fn a_function_of_std_that_cannot_be_lowered_ends_the_run() {
    let target = Target::default();
    // an f-string is not typed yet, so the body is left out, and no fault of it is shown
    let (compiler, krate) = with_standard(
        target,
        "pub broken() int {\n    text := f\"\"\n    1\n}",
        "broken",
        "f() int => broken()",
    );

    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
    assert!(matches!(
        run_f(&compiler, krate, target),
        Err(RunError::NoBody(_))
    ));
}

#[test]
fn a_wrong_body_of_std_is_reported() {
    let (compiler, _) = with_standard(
        Target::default(),
        "pub wrong() u8 => 300",
        "wrong",
        "f() {}",
    );

    let faults: Vec<_> = compiler.faults().iter().collect();
    assert!(
        matches!(faults[..], [CompileFault::Type(fault)]
            if fault.kind().tag() == TypeFaultTag::LiteralOutOfRange),
        "{faults:?}"
    );
}

#[test]
fn a_foreign_function_is_called_on_the_host_by_its_symbol() {
    returns(
        "extern \"C\" (\n    abs(x i32) i32\n)\nf() i32 => abs(-7)",
        Value::Int(7),
    );
    returns(
        "extern \"C\" (\n    #[extern(name(\"abs\"))]\n    magnitude(x i32) i32\n)\nf() i32 => magnitude(-3) + magnitude(4)",
        Value::Int(7),
    );
}

#[test]
fn a_symbol_the_host_does_not_have_ends_the_run() {
    assert_run(
        "extern \"C\" ( nothing() )\nf() { nothing() }",
        Err(RunError::UnknownSymbol("nothing".into())),
    );
}

#[test]
fn a_host_function_declared_otherwise_is_not_called() {
    assert_run(
        "extern \"C\" ( abs(x i64) i64 )\nf() i64 => abs(-1)",
        Err(RunError::ForeignSignature("abs".into())),
    );
}

#[test]
fn every_foreign_declaration_is_checked_before_anything_runs() {
    // the pipeline plan: a symbol the host table lacks is a fault, whether or not it is called
    assert_run(
        "extern \"C\" ( nothing() )\nf() int => 1",
        Err(RunError::UnknownSymbol("nothing".into())),
    );
    assert_run(
        "extern \"C\" ( abs(x i32) i64 )\nf() int => 1",
        Err(RunError::ForeignSignature("abs".into())),
    );
}

#[test]
fn a_foreign_function_of_another_crate_is_called_on_the_host() {
    let target = Target::default();
    let (compiler, krate) = with_standard(
        target,
        "extern \"C\" (\n    pub abs(x i32) i32\n)",
        "abs",
        "f() i32 => abs(-9)",
    );

    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
    assert_eq!(run_f(&compiler, krate, target), Ok(Value::Int(9)));
}

#[test]
fn a_foreign_function_takes_and_gives_c_types() {
    let source = "import std.ffi.CInt\nextern \"C\" ( abs(x CInt) CInt )\nf() CInt => abs(-7)";
    returns(source, Value::Int(7));
    returns(
        "import std.ffi.CInt\nextern \"C\" ( abs(x CInt) CInt )\nf() bool => abs(-2) < abs(3) && abs(1) == 1",
        Value::Bool(true),
    );
}

#[test]
fn a_long_is_as_wide_as_the_target_says() {
    let source = "import std.ffi.{CLong, CULong}\nstruct Pair(a CLong, b u8)\nf() CLong {\n    p := Pair(a: -5, b: 1u8)\n    p.a\n}";
    returns(source, Value::Int(-5));
}

#[test]
fn a_widening_cast_keeps_the_value() {
    returns("f() i64 {\n    n := -5i8\n    i64.(n)\n}", Value::Int(-5));
    returns("f() i32 {\n    n := 200u8\n    i32.(n)\n}", Value::Int(200));
    returns(
        "f() f64 {\n    n := -3i32\n    f64.(n)\n}",
        Value::Float(-3.0),
    );
    returns(
        "f() f64 {\n    n := 1.5f32\n    f64.(n)\n}",
        Value::Float(1.5),
    );
}

#[test]
fn a_c_value_casts_to_a_sol_number() {
    returns(
        "import std.ffi.{CInt, CLong}\nextern \"C\" ( abs(x CInt) CInt )\nf() i64 {\n    n := -7i16\n    i64.(abs(CInt.(n))) + i64.(CLong.(-1))\n}",
        Value::Int(6),
    );
}

#[test]
fn the_bytes_of_a_text_have_its_length() {
    returns("f() uint => [..]u8.(\"héllo\").len()", Value::Uint(6));
    returns(
        "length(bytes &[..]u8) uint => bytes.len()\nf() uint {\n    text := \"abc\"\n    length([..]u8.(text)) + length([..]u8.(\"\"))\n}",
        Value::Uint(3),
    );
}

#[test]
fn a_pointer_is_one_word_of_a_struct() {
    returns(
        "import std.ptr.Ptr\nstruct Buffer(data Ptr<u8>, length uint)\nf() uint {\n    text := \"abcd\"\n    buffer := Buffer(data: Ptr<u8>.(text), length: [..]u8.(text).len())\n    buffer.length\n}",
        Value::Uint(4),
    );
}

/// What `main` of `source` writes, on both targets.
#[track_caller]
fn prints(source: &str, expected: &str) {
    for width in WIDTHS {
        let target = Target {
            pointer_width: width,
            ..Target::default()
        };
        let (compiler, krate) = compiled_for(target, &[(super::root_file(source), source)]);
        assert!(
            compiler.faults().is_empty(),
            "{:?}\n{source}",
            compiler.faults()
        );
        let mut output = Vec::new();
        let result = run_main(&compiler, krate, &mut output, &mut Vec::new()).expect("a `main`");
        assert_eq!(result, Ok(Default::default()), "{width:?}\n{source}");
        assert_eq!(
            String::from_utf8_lossy(&output),
            expected,
            "{width:?}\n{source}"
        );
    }
}

#[test]
fn println_writes_a_line() {
    prints(
        "pub main() {\n    println(\"héllo\")\n    println(\"\")\n}",
        "héllo\n\n",
    );
}

#[test]
fn fizzbuzz() {
    prints(
        "fizzbuzz(last int) {
    mut i := 1
    for i <= last {
        if i % 15 == 0 {
            println(\"FizzBuzz\")
        } else if i % 3 == 0 {
            println(\"Fizz\")
        } else if i % 5 == 0 {
            println(\"Buzz\")
        } else {
            println(i)
        }
        i += 1
    }
}

pub main() {
    fizzbuzz(15)
}",
        "1\n2\nFizz\n4\nBuzz\nFizz\n7\n8\nFizz\nBuzz\n11\nFizz\n13\n14\nFizzBuzz\n",
    );
}

#[test]
fn a_crate_without_main_has_nothing_to_run() {
    let (compiler, krate) = compiled_for(Target::default(), &[("<crate>/src/lib.sol", "f() {}")]);
    assert!(
        compiler
            .run_main(krate, &mut Vec::new(), &mut Vec::new())
            .is_none()
    );
}

#[test]
fn write_goes_only_to_the_console() {
    let declaration = "import std.ffi.{Ptr, CInt, CSize, CSSize}\nextern \"C\" ( write(fd CInt, buffer Ptr<u8>, length CSize) CSSize )\n";
    prints(
        &format!("{declaration}pub main() {{ _ := write(1, Ptr<u8>.(\"abc\"), 2) }}"),
        "ab",
    );
    returns(
        &format!("{declaration}f() i64 => i64.(write(1, Ptr<u8>.(\"abc\"), 3))"),
        Value::Int(3),
    );
    assert_run(
        &format!("{declaration}f() {{ _ := write(3, Ptr<u8>.(\"abc\"), 3) }}"),
        Err(RunError::NotSupported(
            "writing to anything but the console",
        )),
    );
}

#[test]
fn a_pointer_goes_through_a_generic_function_to_c() {
    prints(
        "import std.ffi.{Ptr, CInt, CSize, CSSize}\nextern \"C\" ( write(fd CInt, buffer Ptr<u8>, length CSize) CSSize )\nstruct Held<T>(pointer Ptr<T>)\nkeep<T>(held Held<T>) Ptr<T> => held.pointer\npub main() {\n    held := Held(pointer: Ptr<u8>.(\"abc\"))\n    _ := write(1, keep(held), 3)\n}",
        "abc",
    );
}

#[test]
fn a_host_function_takes_only_the_pointer_it_is_declared_with() {
    assert_run(
        "import std.ffi.{Ptr, CInt, CSize, CSSize}\nextern \"C\" ( write(fd CInt, buffer Ptr<i8>, length CSize) CSSize )\nf() {}",
        Err(RunError::ForeignSignature("write".into())),
    );
}

#[test]
fn a_program_that_is_wrong_is_rejected_by_its_fault() {
    #[track_caller]
    fn faults(source: &str) -> Vec<CompileFault> {
        let (compiler, _) = compiled_for(Target::default(), &[(super::root_file(source), source)]);
        compiler.faults().to_vec()
    }
    let found = faults("pub main() { println(missing) }");
    assert!(
        matches!(&found[..], [CompileFault::Lower(fault)]
            if fault.kind().tag() == LowerFaultTag::UnknownName),
        "{found:?}"
    );
    let found = faults("f(a int, b i64) int => a + b");
    assert!(
        matches!(&found[..], [CompileFault::Type(fault)]
            if fault.kind().tag() == TypeFaultTag::MismatchedOperands),
        "{found:?}"
    );
    let found = faults("f(a int) {}\npub main() { f() }");
    assert!(
        matches!(&found[..], [CompileFault::Type(fault)]
            if fault.kind().tag() == TypeFaultTag::MissingArgument),
        "{found:?}"
    );
}

#[test]
fn a_default_uses_the_parameters_before_it() {
    // GRAMMAR 5.38
    returns(
        "g(a int, b int = a * 10) int => a + b\nf() int => g(2)",
        Value::Int(22),
    );
    returns(
        "g(a int = 1, b int = a + 1, c int = a * 10 + b) int => c\nf() int => g() * 10000 + g(5) * 100 + g(b: 7)",
        Value::Int(12 * 10000 + 56 * 100 + 17),
    );
    returns(
        "struct P(x int)\nP::sum(&this, a int, b int = a + 1) int => this.x + a + b\nf() int {\n    p := P(x: 100)\n    p.sum(2)\n}",
        Value::Int(105),
    );
}

#[test]
fn a_slice_reference_has_one_type_however_it_is_written() {
    // GRAMMAR 3.3: `[&]T` is `&[..]T`
    returns(
        "length(bytes [&]u8) uint => bytes.len()\nf() uint => length([..]u8.(\"ab\"))",
        Value::Uint(2),
    );
}

#[test]
fn an_assignment_reads_its_value_before_it_evaluates_the_place() {
    // the place calls a function that changes what the value reads
    let bump = "bump(r &mut int) &mut int {\n    *r += 1\n    r\n}\n";
    for (assignment, expected) in [
        ("*bump(&mut y) = y", 1),
        ("*bump(&mut y) += y", 3),
        ("*bump(&mut y) = y + 10", 11),
        ("*bump(&mut y) += y * 10", 12),
    ] {
        let source = format!("{bump}f() int {{\n    mut y := 1\n    {assignment}\n    y\n}}");
        returns(&source, Value::Int(expected));
    }
}

#[test]
fn a_value_that_never_ends_leaves_the_function_from_an_operator() {
    returns(
        "f() int {\n    x := 1 + { return 2 }\n    x\n}",
        Value::Int(2),
    );
}

/// The driver faults of a crate whose `main.sol` is `source`.
fn main_faults(source: &str) -> Vec<DriverFaultTag> {
    let (compiler, _) = compiled_with_driver_faults(source);
    compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Driver(fault) => Some(fault.kind.tag()),
            _ => None,
        })
        .collect()
}

fn compiled_with_driver_faults(source: &str) -> (Compiler, CrateId) {
    compiled_from("<crate>/src/main.sol", source)
}

/// The crate whose root file is at `path`.
fn compiled_from(path: &str, source: &str) -> (Compiler, CrateId) {
    let mut file_system = MemoryFileSystem::new();
    file_system.file(path, source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    (compiler, krate)
}

#[test]
fn main_takes_nothing_and_returns_nothing() {
    // GRAMMAR 5.19
    assert_eq!(main_faults("pub main() {}"), []);
    for source in [
        "pub main(code int) {}",
        "pub main() int => 1",
        "pub struct Data(v int)\npub main() Data => Data(v: 1)",
    ] {
        assert_eq!(
            main_faults(source),
            [DriverFaultTag::BadMainSignature],
            "{source}"
        );
    }
}

#[test]
fn a_binary_without_a_main_is_missing_one() {
    assert_eq!(main_faults("f() int => 1"), [DriverFaultTag::MissingMain]);
}

#[test]
fn a_library_has_no_main() {
    // GRAMMAR 5.19: `pub main` belongs to a binary, a private `main` is a function like any other
    for (source, expected) in [
        ("pub main() {}", &[DriverFaultTag::MainInLibrary][..]),
        ("f() int => 1", &[]),
        ("main() {}", &[]),
    ] {
        let (compiler, _) = compiled_from("<crate>/src/lib.sol", source);
        let faults: Vec<_> = compiler
            .faults()
            .iter()
            .map(|fault| match fault {
                CompileFault::Driver(fault) => fault.kind.tag(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(faults, expected, "{source}");
    }
}

#[test]
fn a_main_that_is_not_pub_is_no_main() {
    assert_eq!(main_faults("main() {}"), [DriverFaultTag::MissingMain]);
}

#[test]
fn an_endless_loop_ends_the_run_at_the_step_limit() {
    let (compiler, krate) = compiled_for(
        Target::default(),
        &[("<crate>/src/main.sol", "pub main() { for { } }")],
    );
    let compiler = compiler.with_step_limit(1_000);
    assert_eq!(
        compiler.run_main(krate, &mut Vec::new(), &mut Vec::new()),
        Some(Err(RunError::StepLimit))
    );
}

#[test]
fn generic_functions_run_for_each_type_they_are_used_with() {
    returns(
        "same<T>(x T) T => x\nf() int {\n    a := same(2)\n    b := same(true)\n    c := same(40u8)\n    if b { a + int.(c) } else { 0 }\n}",
        Value::Int(42),
    );
    returns(
        "read<T: AutoClone>(x &T) T => *x\nwrap<T: AutoClone>(x T) T => read(&x)\nf() u8 => wrap(7u8)",
        Value::Uint(7),
    );
}

#[test]
fn generic_structs_and_their_methods_run() {
    returns(
        "struct Pair<A, B>(left A, right B)::{\n    first(&this) &A => &this.left\n    second(&this) &B => &this.right\n}\nf() int {\n    p := Pair(left: 40, right: 2u8)\n    *p.first() + int.(*p.second())\n}",
        Value::Int(42),
    );
    returns(
        "struct Wrap<T>(value T)\nmake<T>(value T) Wrap<Wrap<T>> => Wrap(value: Wrap(value: value))\nf() i64 => make(9i64).value.value",
        Value::Int(9),
    );
}

#[test]
fn a_default_of_a_generic_function_is_computed_where_it_is_declared() {
    returns(
        "add<T>(x T, n int = 2, m int = n + 1) int => n + m\nf() int => add(true)",
        Value::Int(5),
    );
}

#[test]
fn text_is_matched_by_its_bytes() {
    returns(
        "g(t &str) int => match t {\n    \"a\" => 1,\n    \"ab\" | \"\" => 2,\n    \"é\" => 3,\n    _ => 4,\n}\n\
         f() int => g(\"a\") * 10000 + g(\"ab\") * 1000 + g(\"\") * 100 + g(\"é\") * 10 + g(\"b\")",
        Value::Int(12234),
    );
}

#[test]
fn text_is_tested_with_is_and_through_more_references() {
    returns(
        "g(t &&str) int => if t is \"yes\" { 1 } else { 0 }\n\
         f() int => g(&\"yes\") * 10 + g(&\"no\")",
        Value::Int(10),
    );
}

#[test]
fn a_name_beside_a_text_pattern_is_the_text() {
    returns(
        "size(t &str) int => if t is \"abc\" { 3 } else { 0 }\n\
         g(t &str) int => match t {\n    \"\" => 9,\n    other => size(other),\n}\n\
         f() int => g(\"abc\") * 10 + g(\"\")",
        Value::Int(39),
    );
}

#[track_caller]
fn std_gives(standard: &str, imports: &str, main: &str, expected: i64) {
    for pointer_width in WIDTHS {
        let target = Target {
            pointer_width,
            ..Target::default()
        };
        let (compiler, krate) = with_standard(target, standard, imports, main);
        assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
        assert_eq!(
            run_f(&compiler, krate, target),
            Ok(Value::Int(expected.into())),
            "{main}"
        );
    }
}

#[test]
fn a_call_into_another_crate_may_leave_out_a_default() {
    std_gives(
        "pub add(a int, b int = 5) int => a + b",
        "add",
        "f() int => add(1) * 10 + add(1, 2)",
        63,
    );
}

#[test]
fn a_struct_of_another_crate_is_made_by_a_literal() {
    std_gives(
        "pub struct Pair(pub left u8, pub right int)\npub Pair::plus(&this, n int = 5) int => this.right + n",
        "Pair",
        "f() int => Pair(left: 1u8, right: 7).plus()",
        12,
    );
    std_gives(
        "pub struct Held<T>(pub value T)\npub same<T>(v T) T => v",
        "Held, same",
        "f() int => same(Held(value: 4)).value",
        4,
    );
}

#[test]
fn a_literal_of_another_crates_struct_takes_its_field_defaults() {
    std_gives(
        "pub struct Cfg(pub a int = 3, pub b int, pub c int = two() * 2)\ntwo() int => 2",
        "Cfg",
        "f() int {\n    c := Cfg(b: 1, ..)\n    c.a * 100 + c.b * 10 + c.c\n}",
        314,
    );
}

#[test]
fn a_write_past_the_end_of_a_literal_is_out_of_bounds() {
    // the literals are stored one after the other: what follows one is not part of it
    assert_run(
        "import std.ffi.{CInt, CSize, CSSize}\nimport std.ptr.Ptr\n\
         extern \"C\" (\n    write(fd CInt, buffer Ptr<u8>, length CSize) CSSize\n)\n\
         f() int {\n    a := \"ab\"\n    b := \"cd\"\n    _ := write(1, Ptr<u8>.(a), CSize.(3))\n    0\n}",
        Err(RunError::OutOfBounds),
    );
}

#[test]
fn what_cannot_be_typed_of_another_crates_alias_is_a_fault_where_it_is_named() {
    // the declaration is on line 1 of `std`, the use on line 2 of the app
    for app in ["\ng(x Odd) {}", "\ng() { x Odd := 1 }"] {
        let (compiler, _) =
            with_standard(Target::default(), "pub type Odd := Fn(int) int", "Odd", app);
        let faults: Vec<_> = compiler
            .faults()
            .iter()
            .map(|fault| match fault {
                CompileFault::Type(fault) => (fault.kind().tag(), fault.span().start.line),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(faults, [(TypeFaultTag::NotYetSupported, 2)], "{app}");
    }
}

#[test]
fn a_labelled_loop_is_left_and_gone_on_with_from_inside_another() {
    returns(
        "f() int {\n    x := 'outer: for {\n        for { break 'outer 5 }\n    }\n    mut rounds := 0\n    'again: for rounds < 3 {\n        rounds += 1\n        for { continue 'again }\n    }\n    x * 10 + rounds\n}",
        Value::Int(53),
    );
}

#[test]
fn a_division_and_a_shift_assign() {
    returns(
        "f() int {\n    mut x := 40\n    y := 2\n    x /= y\n    x <<= 9\n    x\n}",
        Value::Int(10240),
    );
    panics(
        "f() u8 {\n    mut x := 1u8\n    x <<= 9u8\n    x\n}",
        ShiftOverflow,
    );
}

#[test]
fn a_default_reads_the_parameters_before_it() {
    returns(
        "add(a int, b int = a * 2, c int = a + b) int => a * 100 + b * 10 + c\nf() int => add(3) * 1000 + add(1, 5)",
        Value::Int(369_156),
    );
}

#[test]
fn a_guard_that_writes_the_scrutinee_leaves_the_matched_value() {
    returns(
        "bump(r &mut int) bool {\n    *r += 10\n    false\n}\nf() int {\n    mut n := 1\n    match n {\n        x if bump(&mut n) => x,\n        x => x * 100 + n,\n    }\n}",
        Value::Int(111),
    );
}

#[test]
fn an_enum_with_text_values_prints_its_value() {
    prints(
        "enum Symbol as &str (Plus = \"+\", Arrow = \"=>\")\n\
         show<T: Display>(value T) => println(value)\n\
         pub main() {\n    arrow := Symbol.Arrow\n    println(f\"{Symbol.Plus} {arrow}\")\n    println(&arrow)\n    show(arrow)\n}",
        "+ =>\n=>\n=>\n",
    );
}

#[test]
fn text_is_compared_by_its_bytes() {
    returns(
        "same(a &str, b &str) int => if a == b { 1 } else { 0 }\nf() int => same(\"ab\", \"ab\") * 1000 + same(\"ab\", \"ac\") * 100 + same(\"ab\", \"abc\") * 10 + same(\"\", \"\")",
        Value::Int(1001),
    );
    returns(
        "f() int {\n    text := f\"a{1}\"\n    if text != \"a2\" && \"a1\" == &text { 1 } else { 0 }\n}",
        Value::Int(1),
    );
}

#[test]
fn arrays_and_options_are_compared_by_their_values() {
    // `[dyn]int.[..]` is not built
    returns(
        "list(a int, b int, count int) [dyn]int {\n    mut made := [dyn]int.()\n    made.push(a)\n    if count > 1 { made.push(b) }\n    made\n}\n\
         same(a [dyn]int, b [dyn]int) int => if a == b { 1 } else { 0 }\n\
         f() int => same(list(1, 2, 2), list(1, 2, 2)) * 100 + same(list(1, 2, 2), list(1, 3, 2)) * 10 + same(list(1, 2, 1), list(1, 2, 2))",
        Value::Int(100),
    );
    returns(
        "same(a ?int, b ?int) int => if a == b { 1 } else { 0 }\nf() int => same(Some(1), Some(1)) * 1000 + same(Some(1), Some(2)) * 100 + same(Some(1), None) * 10 + same(None, None)",
        Value::Int(1001),
    );
}

#[test]
fn text_arrays_and_options_have_a_debug() {
    prints(
        "pub main() {\n    text := \"a\\\"b\\\\c\\nd\"\n    println(f\"{text:?}\")\n    mut numbers := [dyn]int.()\n    numbers.push(1)\n    numbers.push(2)\n    println(f\"{numbers:?}\")\n    nothing := [dyn]int.()\n    println(f\"{nothing:?}\")\n    some ?&str := Some(\"é\")\n    println(f\"{some:?}\")\n    empty ?int := None\n    println(f\"{empty:?}\")\n}",
        "\"a\\\"b\\\\c\\nd\"\n[1, 2]\n[]\nSome(\"é\")\nNone\n",
    );
}

#[test]
fn an_enum_is_compared_by_its_variant_and_payload() {
    returns(
        "enum Token (Plus, Minus, Number(int), Span(start int, end int))\n\
         same(a Token, b Token) int => if a == b { 1 } else { 0 }\n\
         f() int => same(.Plus, .Plus) + same(.Plus, .Minus) * 10 + same(.Number(1), .Number(1)) * 100 + same(.Number(1), .Number(2)) * 1000 + same(.Span(start: 1, end: 2), .Span(start: 1, end: 2)) * 10000 + same(.Span(start: 1, end: 2), .Span(start: 1, end: 3)) * 100000 + same(.Number(1), .Plus) * 1000000",
        Value::Int(10101),
    );
    returns(
        "enum Tree<T> (Leaf, Node(T, T))\n\
         same<T: PartialEq>(a T, b T) int => if a != b { 0 } else { 1 }\n\
         node() Tree<int> => .Node(1, 2)\n\
         leaf() Tree<int> => .Leaf\n\
         f() int => same(node(), node()) * 10 + same(leaf(), node())",
        Value::Int(10),
    );
}

#[test]
fn an_enum_has_a_debug() {
    prints(
        "enum Token (Plus, Number(int), Span(start int, end int), Text(&'static str, ?Kind))\n\
         enum Kind (A, B)\n\
         pub main() {\n    plus := Token.Plus\n    println(f\"{plus:?}\")\n    number := Token.Number(7)\n    println(f\"{number:?}\")\n    span := Token.Span(start: 1, end: 2)\n    println(f\"{span:?}\")\n    text := Token.Text(\"a\", Some(Kind.B))\n    println(f\"{text:?}\")\n}",
        "Plus\nNumber(7)\nSpan(start: 1, end: 2)\nText(\"a\", Some(B))\n",
    );
}

#[test]
fn a_number_is_printed_with_its_first_digit_first() {
    prints(
        "pub main() {\n    println(1234567890)\n    println(-1234)\n    println(0)\n    println(i8.MIN)\n    println(i128.MIN)\n    smallest := i8.MIN\n    println(smallest.unsignedAbs())\n    five := -5\n    println(five.unsignedAbs())\n}",
        "1234567890\n-1234\n0\n-128\n-170141183460469231731687303715884105728\n128\n5\n",
    );
}

/// A `char` goes to a sink as its UTF-8 bytes (O174): to the console, into a `StringBuilder`, and through the
/// provided `writeChar` of a sink that only writes text.
#[test]
fn a_char_is_written_as_utf8() {
    prints(
        "struct Letter(value char)\nLetter::impl Display fmt(&this, f &mut Formatter&) Res<none, FmtError> => f.writeChar(this.value)\npub main() {\n    println(Letter(value: 'a'))\n    println(Letter(value: 'é'))\n    println(Letter(value: '€'))\n    println(Letter(value: '😀'))\n    mut built := StringBuilder.()\n    built.push('é')\n    built.push('😀')\n    println(str.(built))\n}",
        "a\né\n€\n😀\né😀\n",
    );
    prints(
        "import std.fmt.Sink\nstruct Kept(text StringBuilder)\nKept::impl Sink write(&mut this, text &str) Res<none, FmtError> {\n    this.text.pushStr(text)\n    Ok(())\n}\npub main() {\n    mut kept := Kept(text: StringBuilder.())\n    _ := kept.writeChar('é')\n    _ := kept.writeChar('€')\n    println(kept.text.len())\n    println(str.(kept.text))\n}",
        "5\né€\n",
    );
}
