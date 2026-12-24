//! The `Compiler` runs typeck for every crate but `std`, and default values are typed like any other value
//! (GRAMMAR 2.6, 5.38).

use faults::Faultable;
use typeck::TypeFaultTag::{self, FloatToInt, LiteralOutOfRange};

use super::typeck_items::{compiled, typed_bodies};
use crate::CompileFault;

fn type_faults(source: &str) -> Vec<TypeFaultTag> {
    let (compiler, _) = compiled(source);
    compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Type(fault) => Some(fault.kind().tag()),
            _ => None,
        })
        .collect()
}

#[test]
fn compiling_a_crate_types_it() {
    let (compiler, krate) = compiled("f(x int) int => x\ng() { x u8 := 300 }");
    let data = compiler.crate_data(krate).expect("compiled");

    assert_eq!(data.thir().expect("typed").items().count(), 2);
    assert_eq!(type_faults("g() { x u8 := 300 }"), [LiteralOutOfRange]);
}

#[test]
fn std_is_typed_and_lowered_and_what_is_not_supported_in_it_is_not_reported() {
    let (compiler, _) = compiled("pub main() {}");
    let std = compiler.crates().by_name("std").expect("std").krate();
    let data = compiler.crate_data(std).expect("std");

    assert!(data.thir().is_some());
    assert!(data.mir().is_some());
    assert!(data.layouts().is_some());
    assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
}

#[test]
fn a_default_value_has_the_type_of_its_parameter() {
    assert_eq!(type_faults("f(a int = 1.5) {}"), [FloatToInt]);
    assert_eq!(type_faults("f(a u8 = 300) {}"), [LiteralOutOfRange]);

    let (text, tags) = typed_bodies("f(a int, b u8 = 2) {}");
    assert!(tags.is_empty(), "{tags:?}");
    assert!(text.contains("f.b = 2u8\n"), "{text}");
}

#[test]
fn a_default_value_has_the_type_of_its_field() {
    assert_eq!(type_faults("struct Data(a u8 = 300)"), [LiteralOutOfRange]);

    let (text, tags) = typed_bodies("struct Data(a int, b bool = true)");
    assert!(tags.is_empty(), "{tags:?}");
    assert!(text.contains("Data.b = true\n"), "{text}");
}
