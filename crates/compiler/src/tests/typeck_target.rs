//! `int` and `uint` are as wide as a pointer of the target (GRAMMAR 5.33).

use faults::Faultable;
use typeck::TypeFaultTag::{self, LiteralOutOfRange, NonExhaustiveMatch};

use super::typeck_items::compiled_for;
use crate::{CompileFault, PointerWidth, Target};

/// The type faults of `source` compiled for pointers of `pointer_width`.
fn faults(pointer_width: PointerWidth, source: &str) -> Vec<TypeFaultTag> {
    let target = Target {
        pointer_width,
        ..Target::default()
    };
    let (compiler, _) = compiled_for(target, &[(super::root_file(source), source)]);
    compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Type(fault) => Some(fault.kind().tag()),
            _ => None,
        })
        .collect()
}

/// `source` types on both targets.
fn fits_both(source: &str) {
    assert_eq!(faults(PointerWidth::Bits32, source), [], "32: {source}");
    assert_eq!(faults(PointerWidth::Bits64, source), [], "64: {source}");
}

/// `source` types on 64 bits and has the fault `tag` on 32.
fn too_wide_for_32(source: &str, tag: TypeFaultTag) {
    assert_eq!(faults(PointerWidth::Bits32, source), [tag], "32: {source}");
    assert_eq!(faults(PointerWidth::Bits64, source), [], "64: {source}");
}

#[test]
fn the_range_of_int_follows_the_target() {
    fits_both("f() { a int := 2147483647\n b int := -2147483648 }");
    too_wide_for_32("f() { a int := 2147483648 }", LiteralOutOfRange);
    too_wide_for_32("f() { a int := -2147483649 }", LiteralOutOfRange);
    too_wide_for_32("f() { a := 2147483648 }", LiteralOutOfRange);
    too_wide_for_32("f() { a := 2147483648int }", LiteralOutOfRange);
    too_wide_for_32("const BIG int := 2147483648", LiteralOutOfRange);
}

#[test]
fn the_range_of_uint_follows_the_target() {
    fits_both("f() { a uint := 4294967295 }");
    too_wide_for_32("f() { a uint := 4294967296 }", LiteralOutOfRange);
}

#[test]
fn a_type_of_a_fixed_width_does_not_follow_the_target() {
    fits_both("f() { a i64 := 2147483648\n b u64 := 4294967296 }");
}

#[test]
fn a_match_covers_every_value_of_the_target() {
    let int = "f(n int) { match n { -2147483648..=2147483647 => {} } }";
    assert_eq!(faults(PointerWidth::Bits32, int), []);
    assert_eq!(faults(PointerWidth::Bits64, int), [NonExhaustiveMatch]);

    let uint = "f(n uint) { match n { 0..=4294967295 => {} } }";
    assert_eq!(faults(PointerWidth::Bits32, uint), []);
    assert_eq!(faults(PointerWidth::Bits64, uint), [NonExhaustiveMatch]);
}
