//! `extern "C" ( .. )` blocks (GRAMMAR 5.21).

use super::file::{assert_fault, ok};
use crate::FaultTag;

#[test]
fn a_block_holds_signatures() {
    let source = "#[link(\"c\")]\nextern \"C\" (\n    // explicit symbol\n    #[extern(name(\"abs\"))]\n    cAbs(x i32) i32\n    pub max(a i32, b i32) i32\n    unsafe free(ptr int)\n)";

    assert_eq!(
        ok(source),
        "#[link(\"c\")]\nextern \"C\" (\n    #[extern(name(\"abs\"))]\n    cAbs(x i32) i32\n    pub max(a i32, b i32) i32\n    unsafe free(ptr int) none\n)"
    );
}

#[test]
fn a_block_may_be_on_one_line_or_empty() {
    assert_eq!(
        ok("extern \"C\" ( unsafe sqrt(x f64) f64 )\nf() {}"),
        "extern \"C\" (\n    unsafe sqrt(x f64) f64\n)\nf() none {}"
    );
    assert_eq!(ok("extern \"C\" ()"), "extern \"C\" ()");
}

#[test]
fn a_function_of_a_block_has_no_body() {
    assert_fault(
        "extern \"C\" ( unsafe sqrt(x f64) f64 { x } )",
        FaultTag::BodyInExternBlock,
    );
    assert_fault(
        "extern \"C\" (\n    one() int => 1\n    two() int\n)",
        FaultTag::BodyInExternBlock,
    );
}

#[test]
fn only_the_abi_c_exists() {
    assert_fault("extern \"Rust\" ( unsafe f() )", FaultTag::UnknownAbi);
}

#[test]
fn a_symbol_is_only_named_inside_a_block() {
    assert_fault(
        "#[extern(name(\"abs\"))]\nf() {}",
        FaultTag::MisplacedExternAttribute,
    );
}

#[test]
fn a_symbol_is_named_by_a_string() {
    assert_fault(
        "extern \"C\" ( #[extern(name(abs))] f() )",
        FaultTag::ExpectedExactToken,
    );
}

#[test]
fn a_function_of_a_block_has_no_generics() {
    assert_fault("extern \"C\" ( f<T>(x i32) )", FaultTag::ExpectedExactToken);
}
