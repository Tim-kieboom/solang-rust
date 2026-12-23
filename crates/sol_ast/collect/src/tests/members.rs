//! Members of one owner may not repeat a name (GRAMMAR 2, O147). The sources are real sol text.

use super::collect_all;
use crate::CollectFaultTag;

fn tags(sources: &[(&str, &str)]) -> Vec<CollectFaultTag> {
    collect_all(sources)
        .faults
        .iter()
        .map(|fault| fault.kind.tag())
        .collect()
}

fn one(source: &str) -> Vec<CollectFaultTag> {
    tags(&[("src/main.sol", source)])
}

#[test]
fn two_fields_of_one_name_are_a_duplicate() {
    assert_eq!(
        one("struct Point(x int, x int)"),
        [CollectFaultTag::DuplicateItem]
    );
}

#[test]
fn two_variants_of_one_name_are_a_duplicate() {
    assert_eq!(
        one("enum Color(Red, Red)"),
        [CollectFaultTag::DuplicateItem]
    );
}

#[test]
fn two_methods_of_one_name_in_different_blocks_and_files_are_a_duplicate() {
    let source = "struct Point(x int)\nPoint::area(&this) int => 1\nPoint::area(&this) int => 2";
    assert_eq!(one(source), [CollectFaultTag::DuplicateItem]);

    let across_files = tags(&[
        (
            "src/a.sol",
            "struct Point(x int)\nPoint::area(&this) int => 1",
        ),
        ("src/b.sol", "Point::area(&this) int => 2"),
    ]);
    assert_eq!(across_files, [CollectFaultTag::DuplicateItem]);
}

#[test]
fn a_variant_and_a_method_of_one_name_on_one_enum_are_a_duplicate() {
    let source = "enum Color(Red, Green)\nColor::Red(&this) int => 1";
    assert_eq!(one(source), [CollectFaultTag::DuplicateItem]);
}

#[test]
fn two_trait_items_of_one_name_are_a_duplicate() {
    let source = "trait Describe {\n name(&this) str\n name(&this) int\n}";
    assert_eq!(one(source), [CollectFaultTag::DuplicateItem]);
}

#[test]
fn the_same_name_on_different_owners_is_fine() {
    let source =
        "struct A(x int)\nstruct B(x int)\nA::area(&this) int => 1\nB::area(&this) int => 1";
    assert!(one(source).is_empty());
}

#[test]
fn a_field_and_a_method_of_one_name_are_no_duplicate_item() {
    // that is `FieldMethodClash` (GRAMMAR 5.26), reported by a later stage
    let source = "struct Point(x int)\nPoint::x(&this) int => 1";
    assert!(one(source).is_empty());
}
