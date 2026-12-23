//! Attributes and doc comments (GRAMMAR 5.11). The parser keeps the name and the argument tokens.

use super::file::{assert_fault, faults_of, ok};
use crate::FaultTag;

#[test]
fn an_attribute_goes_in_front_of_a_function() {
    assert_eq!(
        ok("#[inline] add() => 1"),
        "#[inline]\nadd() none {\n    1\n}"
    );
    assert_eq!(ok("#[inline]\nadd() {}"), "#[inline]\nadd() none {}");
}

#[test]
fn attributes_stack_and_take_arguments() {
    assert_eq!(
        ok("#[if(test)]\n#[shouldPanic(\"message\")]\nf() {}"),
        "#[if(test)]\n#[shouldPanic(\"message\")]\nf() none {}"
    );
}

#[test]
fn attribute_arguments_may_hold_balanced_brackets() {
    assert_eq!(
        ok("#[x(a, (b), [c])]\nf() {}"),
        "#[x(a, (b), [c])]\nf() none {}"
    );
    assert_eq!(
        ok("#[display(f\"{it.0}\")]\nf() {}"),
        "#[display(f\"{it.0}\")]\nf() none {}"
    );
}

#[test]
fn an_attribute_without_parentheses_has_no_arguments() {
    assert_eq!(ok("#[ignore]\nf() {}"), "#[ignore]\nf() none {}");
    assert_eq!(
        ok("#[ignore(\"slow\")]\nf() {}"),
        "#[ignore(\"slow\")]\nf() none {}"
    );
}

#[test]
fn the_question_mark_attribute_is_an_ordinary_attribute() {
    assert_eq!(
        ok("union E(#[?] Early(int), Other)"),
        "union E(\n    #[?]\n    Early(int),\n    Other,\n)"
    );
}

#[test]
fn a_file_may_start_with_inner_attributes() {
    assert_eq!(ok("#![if(test)]\nf() {}"), "#![if(test)]\nf() none {}");
    assert_eq!(
        ok("#![if(test)]\n#![inline]\nf() {}"),
        "#![if(test)]\n#![inline]\nf() none {}"
    );
}

#[test]
fn fields_and_variants_take_attributes() {
    assert_eq!(
        ok("struct S(#[from] a int, b int)"),
        "struct S(\n    #[from]\n    a int,\n    b int,\n)"
    );
    assert_eq!(
        ok("enum Color as u8 (#[default] Red = 1, Green)"),
        "enum Color as u8 (\n    #[default]\n    Red = 1,\n    Green,\n)"
    );
}

#[test]
fn a_statement_takes_attributes() {
    assert_eq!(
        ok("f() { #[x] a := 1 }"),
        "f() none {\n    #[x]\n    a := 1\n}"
    );
}

#[test]
fn an_item_in_the_middle_of_a_file_takes_attributes() {
    assert_eq!(
        ok("a() {}\n#[inline]\nb() {}"),
        "a() none {}\n#[inline]\nb() none {}"
    );
}

#[test]
fn an_attribute_is_not_allowed_before_an_expression() {
    assert_fault("f() { x := #[inline] 1 }", FaultTag::MisplacedAttribute);
    assert_fault("f() { #[inline] 1 + 2 }", FaultTag::MisplacedAttribute);
}

#[test]
fn a_malformed_attribute_is_a_fault() {
    assert_fault("#[inline\nf() {}", FaultTag::ExpectedExactToken);
    assert_fault("#[]\nf() {}", FaultTag::ExpectedExactToken);
    assert_fault("#[x(a]\nf() {}", FaultTag::ExpectedExactToken);
    assert_fault("#[x]", FaultTag::ExpectedItem);
}

#[test]
fn an_inner_attribute_must_come_first() {
    assert_fault("f() {}\n#![inline]", FaultTag::MisplacedInnerAttribute);
}

#[test]
fn a_doc_comment_is_a_doc_attribute() {
    assert_eq!(ok("///adds\nf() {}"), "#[doc(\"adds\")]\nf() none {}");
}

#[test]
fn consecutive_doc_lines_join_with_a_newline() {
    assert_eq!(ok("///a\n///b\nf() {}"), "#[doc(\"a\\nb\")]\nf() none {}");
}

#[test]
fn doc_comments_and_attributes_mix() {
    assert_eq!(
        ok("///adds\n#[inline]\nf() {}"),
        "#[doc(\"adds\")]\n#[inline]\nf() none {}"
    );
}

#[test]
fn a_top_level_doc_documents_the_file() {
    assert_eq!(ok("//!top\nf() {}"), "#![doc(\"top\")]\nf() none {}");
}

#[test]
fn fields_variants_and_methods_take_docs() {
    assert_eq!(
        ok("struct S(\n///field a\na int)"),
        "struct S(\n    #[doc(\"field a\")]\n    a int,\n)"
    );
    assert_eq!(
        ok("///gets\nData::get(this) int => 1"),
        "#[doc(\"gets\")]\nData::get(this) int {\n    1\n}"
    );
}

#[test]
fn four_slashes_are_a_plain_comment() {
    assert_eq!(ok("//// not a doc\nf() {}"), "f() none {}");
}

#[test]
fn a_doc_before_an_expression_is_misplaced() {
    assert_fault("f() { ///x\n 1 }", FaultTag::MisplacedDoc);
    assert_fault("f() { x := ///x\n 1 }", FaultTag::MisplacedDoc);
}

#[test]
fn a_dangling_doc_at_the_end_of_a_file_is_a_fault() {
    assert_fault("f() {}\n///nothing follows", FaultTag::MisplacedDoc);
}

#[test]
fn comments_between_attributes_are_ignored() {
    assert_eq!(
        ok("#[a]\n// plain\n#[b]\nf() {}"),
        "#[a]\n#[b]\nf() none {}"
    );
}

#[test]
fn an_import_takes_attributes_and_docs() {
    // GRAMMAR 5.11 (`#[if(test)] import ..`, O30): they were dropped without a word
    assert_eq!(
        ok("#[if(test)]\nimport crate.a\nf() {}"),
        "#[if(test)]\nimport crate.a\nf() none {}"
    );
    assert_eq!(
        ok("#[x]\nimport crate.a.{b, c}\nf() {}"),
        "#[x]\nimport crate.a.{b, c}\nf() none {}"
    );
    // a group of paths is several imports, and each carries the attributes
    assert_eq!(
        ok("#[x]\nimport (\n crate.a\n crate.b\n)\nf() {}"),
        "#[x]\nimport crate.a\n#[x]\nimport crate.b\nf() none {}"
    );
    assert!(faults_of("/// docs\nimport std.io\nf() {}").is_empty());
}

#[test]
fn an_import_without_an_attribute_is_fine() {
    assert!(faults_of("import std.io\nf() {}").is_empty());
}
