//! Constants: those of a package (GRAMMAR 2.5 and 5.19), associated constants (2.3 and 5.13), and the
//! `MaxValue` and `MinValue` of `std.num`.

use faults::Faultable;
use interpreter::Value;
use typeck::TypeFaultTag;

use super::{
    interpreter::run_f,
    printing::prints,
    typeck_items::{compiled, compiled_for},
};
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode, Target};

#[track_caller]
fn assert_type_fault(source: &str, expected: TypeFaultTag) {
    let (compiler, _) = compiled(source);
    let found: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect();
    assert_eq!(found, [expected], "{source}");
}

#[test]
fn an_integer_type_has_its_largest_and_smallest_value() {
    prints(
        "pub main() {\n    println(u8.MAX)\n    println(u8.MIN)\n    println(i8.MIN)\n    println(i16.MAX)\n    println(i32.MIN)\n    println(u32.MAX)\n    println(i64.MIN)\n    println(u64.MAX)\n    println(uint.MAX)\n}",
        "255\n0\n-128\n32767\n-2147483648\n4294967295\n-9223372036854775808\n18446744073709551615\n18446744073709551615\n",
    );
    prints(
        "pub main() {\n    println(u128.MAX)\n    println(i128.MIN)\n    println(i128.MAX)\n}",
        "340282366920938463463374607431768211455\n-170141183460469231731687303715884105728\n170141183460469231731687303715884105727\n",
    );
}

#[test]
fn a_float_and_a_char_have_them_too() {
    prints(
        "pub main() {\n    println(f64.MAX > 1.0e308)\n    println(f64.MIN == -f64.MAX)\n    println(f32.MAX > 3.0e38)\n    println(f32.MIN < -3.0e38)\n    println(char.MAX > 'z')\n    println(char.MIN < 'a')\n}",
        "true\ntrue\ntrue\ntrue\ntrue\ntrue\n",
    );
}

#[test]
fn a_bound_reads_the_constant_of_the_type_it_is_given() {
    prints(
        "largest<T: MaxValue>() T => T.MAX\nisSmallest<T: MinValue + PartialOrd>(value T) bool => value == T.MIN\npub main() {\n    a u8 := largest()\n    b i16 := largest()\n    println(a)\n    println(b)\n    println(isSmallest(u8.MIN))\n    println(isSmallest(a))\n}",
        "255\n32767\ntrue\nfalse\n",
    );
}

#[test]
fn a_trait_gives_a_default_that_an_impl_may_replace() {
    prints(
        "trait Shape {\n    const SIDES u8 => 0\n    sides(&this) u8 => This.SIDES\n}\nstruct Circle(size u8)\nCircle::impl Shape {}\nstruct Square(size u8)\nSquare::impl Shape { const SIDES u8 => 4 }\npub main() {\n    println(Circle(size: 1).sides())\n    println(Square(size: 1).sides())\n    println(Square.SIDES)\n}",
        "0\n4\n4\n",
    );
}

#[test]
fn a_constant_of_a_trait_is_in_each_of_its_impls() {
    assert_type_fault(
        "trait Named { const ID u8 }\nstruct A(x u8)\nA::impl Named {}",
        TypeFaultTag::MissingTraitMethod,
    );
}

#[test]
fn what_is_not_built_of_constants_is_not_typed() {
    // a value is `const` code (GRAMMAR 5.13)
    assert_type_fault(
        "trait Named { const ID u8 }\none() u8 => 1\nstruct A(x u8)\nA::impl Named { const ID u8 => one() }",
        TypeFaultTag::NotYetSupported,
    );
    // nor is a method a constant
    assert_type_fault(
        "trait Named { const ID u8 }\nstruct A(x u8)\nA::impl Named { ID() u8 => 1 }",
        TypeFaultTag::TraitItemMismatch,
    );
    // a constant is not called
    assert_type_fault("f() u8 => u8.MAX()", TypeFaultTag::NotYetSupported);
}

#[test]
fn a_trait_with_a_constant_has_no_objects() {
    // GRAMMAR 5.18
    assert_type_fault(
        "trait Named { const ID u8 => 1 }\nf(a &dyn Named) {}",
        TypeFaultTag::NotObjectSafe,
    );
}

#[test]
fn a_constant_of_a_package_has_its_value_where_it_is_used() {
    prints(
        "const LIMIT u8 := 10\nconst LOW := -5\nconst ON := !false\nconst MARK := 'x'\nconst HALF f64 := 0.5\nconst NAME &str := \"sol\"\npub const PLAIN := \"gol\"\nname() &'static str => NAME\ndouble(value u8) u8 => value + value\npub main() {\n    println(LIMIT)\n    println(LOW + 1)\n    println(ON)\n    println(MARK == 'x')\n    println(HALF < 1.0)\n    println(name())\n    println(PLAIN)\n    println(double(LIMIT))\n    println(LIMIT + LIMIT)\n}",
        "10\n-4\ntrue\ntrue\ntrue\nsol\ngol\n20\n20\n",
    );
}

#[test]
fn a_constant_may_be_written_after_what_uses_it() {
    prints("pub main() {\n    println(LAST)\n}\nconst LAST := 3", "3\n");
}

#[test]
fn a_public_constant_is_used_by_another_package() {
    let main = "import crate.limits.{MAX, NAME}\nf() &'static str => if MAX == 40 { NAME } else { \"\" }\n";
    let limits = "pub const MAX := 40\npub const NAME &str := \"ab\"\n";
    let target = Target::default();
    let (compiler, krate) = compiled_for(
        target,
        &[
            (super::root_file(main), main),
            ("<crate>/src/limits/limits.sol", limits),
        ],
    );
    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
    assert_eq!(run_f(&compiler, krate, target), Ok(Value::Str("ab".into())));
}

#[test]
fn a_private_constant_stays_in_its_package() {
    let main = "import crate.limits.{MAX}\nf() int => MAX\n";
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(main), main);
    file_system.file("<crate>/src/limits/limits.sol", "const MAX := 40\n");
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    // the import and the use each say it
    let names: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Resolve(fault) => fault.name(),
            CompileFault::Lower(fault) => fault.name(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(!names.is_empty());
    assert!(names.iter().all(|name| *name == "PrivateItem"), "{names:?}");
}

#[test]
fn a_constant_has_its_type_where_it_is_used() {
    assert_type_fault(
        "const COUNT := 3\nf() bool => COUNT",
        TypeFaultTag::MismatchedTypes,
    );
}

#[test]
fn a_constant_is_not_assigned() {
    // GRAMMAR 5.19
    assert_type_fault(
        "const COUNT := 3\nf() { COUNT = 4 }",
        TypeFaultTag::AssignToConst,
    );
    assert_type_fault(
        "const COUNT := 3\nf() { COUNT += 1 }",
        TypeFaultTag::AssignToConst,
    );
}

#[test]
fn a_constant_is_not_worked_out_by_a_function_that_is_not_const() {
    assert_type_fault(
        "one() u8 => 1\nconst N u8 := one()",
        TypeFaultTag::NotYetSupported,
    );
}

/// The names of the faults of `source`, those of every stage.
#[track_caller]
fn gives(source: &str, expected: &[&str]) {
    let (compiler, _) = compiled(source);
    let names: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(names, expected, "{source}");
}

#[test]
fn an_associated_constant_is_a_const_expression() {
    prints(
        "const twice(n u8) u8 => n * 2\nconst BASE u8 := 3\ntrait Shape {\n    const SIDES u8 => 1 + 1\n    const TWICE u8 => twice(This.SIDES)\n}\nstruct Line(x u8)\nLine::impl Shape {}\nstruct Square(x u8)\nSquare::impl Shape { const SIDES u8 => BASE + 1 }\npub main() {\n    println(Line.SIDES)\n    println(Line.TWICE)\n    println(Square.SIDES)\n    println(Square.TWICE)\n}",
        "2\n4\n4\n8\n",
    );
}

#[test]
fn an_associated_constant_is_worked_out_when_it_is_compiled() {
    let of = |value: &str| {
        format!("trait T {{ const N u8 }}\nstruct A(x u8)\nA::impl T {{ const N u8 => {value} }}")
    };
    gives(&of("200 + 100"), &["ConstOverflow"]);
    gives(&of("1 / 0"), &["ConstDivideByZero"]);
    gives(&of("A.N + 1"), &["ConstCycle"]);
    gives(
        "trait T {\n    const A u8\n    const B u8\n}\nstruct S(x u8)\nS::impl T {\n    const A u8 => S.B\n    const B u8 => S.A\n}",
        &["ConstCycle"],
    );
}

#[test]
fn an_associated_constant_is_an_array_length() {
    gives(
        "trait T { const N uint }\nstruct S(x u8)\nS::impl T { const N uint => 1 + 2 }\nf(a &[S.N]u8) &[3]u8 => a\ng(a &[S.N * 2]u8) &[6]u8 => a",
        &[],
    );
}

#[test]
fn an_int_has_its_largest_and_smallest_value() {
    // of the width of the target (GRAMMAR 5.33); `prints` runs both
    prints(
        "pub main() {\n    println(int.MIN < 0)\n    println(int.MAX > 2147483646)\n    println(int.MIN == -int.MAX - 1)\n    println(int.MAX / 2 > 0)\n}",
        "true\ntrue\ntrue\ntrue\n",
    );
}

#[test]
fn a_const_function_makes_an_empty_growable_array() {
    prints(
        "const empty() [dyn]int => [dyn]int.()\npub main() {\n    println(empty().len())\n}",
        "0\n",
    );
}

#[test]
fn a_const_function_asks_a_growable_array_its_length() {
    prints(
        "const count() uint => [dyn]int.().len()\npub main() {\n    println(count())\n}",
        "0\n",
    );
}
