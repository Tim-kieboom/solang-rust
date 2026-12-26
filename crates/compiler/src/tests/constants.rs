//! Associated constants (GRAMMAR 2.3 and 5.13), and the `MaxValue` and `MinValue` of `std.num`.

use faults::Faultable;
use typeck::TypeFaultTag;

use super::{printing::prints, typeck_items::compiled};
use crate::CompileFault;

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
    // no constant evaluator yet (slice 4), so only a literal is a value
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
