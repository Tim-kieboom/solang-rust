//! Literals the lexer now produces (GRAMMAR 5.1 and 5.24): suffixes, byte strings, raw strings, format strings.

use super::file::{assert_fault, assert_literal_fault, faults_of, ok};
use crate::FaultTag;
use tokenizer::error::ParseTag;

fn value(source: &str) -> String {
    ok(&format!("f() => {source}"))
}

fn printed(literal: &str) -> String {
    format!("f() none {{\n    {literal}\n}}")
}

#[test]
fn numbers_keep_their_type_suffix() {
    assert_eq!(value("1u8"), printed("1u8"));
    assert_eq!(value("1_000_u32"), printed("1000u32"));
    assert_eq!(value("2.5f32"), printed("2.5f32"));
    assert_eq!(value("0xFF_u8"), printed("255u8"));
    assert_eq!(value("7u128"), printed("7u128"));
}

#[test]
fn a_negated_suffixed_number_prints_as_written() {
    assert_eq!(value("-5i8"), printed("-5i8"));
    assert_eq!(value("-2.5f64"), printed("-2.5f64"));
}

#[test]
fn a_suffixed_number_may_start_a_member_access_or_a_range() {
    assert_eq!(value("1u8..3u8"), printed("1u8..3u8"));
}

#[test]
fn a_bad_suffix_is_a_fault() {
    assert_literal_fault("f() => 1bool", ParseTag::BadSuffix);
    assert_literal_fault("f() => 2.5u8", ParseTag::BadSuffix);
    assert_literal_fault("f() => 1else", ParseTag::BadSuffix);
}

#[test]
fn a_negative_unsigned_suffix_is_a_fault() {
    assert_fault("f() => -1u8", FaultTag::LiteralOutOfRange);
}

#[test]
fn a_literal_too_big_for_its_suffix_is_a_fault() {
    assert_fault("f() => 256u8", FaultTag::LiteralOutOfRange);
    assert_fault("f() => 128i8", FaultTag::LiteralOutOfRange);
    assert!(faults_of("f() => -128i8").is_empty());
}

#[test]
fn a_byte_string_is_bytes() {
    assert_eq!(value("b\"hi\""), printed("b\"hi\""));
    assert_eq!(value("b\"\\xFF\\x00\""), printed("b\"\\xFF\\x00\""));
}

#[test]
fn a_raw_string_is_a_plain_string_with_its_text_unchanged() {
    assert_eq!(value("r\"a\\nb\""), printed("\"a\\\\nb\""));
    assert_eq!(value("r#\"say \"hi\"\"#"), printed("\"say \\\"hi\\\"\""));
}

#[test]
fn escapes_are_resolved() {
    assert_eq!(value("\"a\\x41\\n\""), printed("\"aA\\n\""));
}

#[test]
fn a_string_may_span_lines() {
    assert_eq!(value("\"a\nb\""), printed("\"a\\nb\""));
    assert_eq!(value("\"ab\\\n    cd\""), printed("\"abcd\""));
}

#[test]
fn a_format_string_is_a_literal_of_its_own_kind() {
    assert_eq!(value("f\"a {x} b\""), printed("f\"a {x} b\""));
    assert_eq!(value("fstr\"{x:?}\""), printed("fstr\"{x:?}\""));
    assert_eq!(value("f\"{{literal}}\""), printed("f\"{{literal}}\""));
}

#[test]
fn a_lexical_fault_reaches_the_file_faults() {
    assert_literal_fault("f() => \"\\q\"", ParseTag::UnknownEscapeInString);
    assert_literal_fault("f() => \"\\u{110000}\"", ParseTag::BadUnicodeEscape);
    assert_literal_fault("f() => b\"é\"", ParseTag::NonAsciiInByteString);
}

#[test]
fn an_unterminated_string_does_not_hide_the_next_line() {
    let faults = faults_of("f() => \"oops\ng() => 1");
    assert_eq!(faults, [FaultTag::Token], "{faults:?}");
}

#[test]
fn an_unterminated_block_comment_is_a_fault_the_parser_does_not_report_twice() {
    // GRAMMAR 1, O144
    assert_literal_fault("f() => 1 /* never closed", ParseTag::UnterminatedComment);
    assert_eq!(faults_of("f() => 1 /* never closed").len(), 1);
}

#[test]
fn a_line_that_starts_with_a_double_deref_continues_the_previous_line() {
    // GRAMMAR 1.2 rule 3, O145: `**` is binary-only at the start of a line, so this is `a ** p = 3`
    let source = "f() {\n x := a\n **p = 3\n}";
    assert_fault(source, FaultTag::ExpectedStatementEnd);
    ok("f() {\n *(*p) = 3\n}");
    ok("f() {\n x := **p\n}");
}

#[test]
fn a_bare_type_with_a_dot_is_its_cast_as_a_value() {
    assert_eq!(value("apply(int., 1)"), printed("apply(int., 1)"));
    assert_eq!(value("apply(Point.)"), printed("apply(Point.)"));
    assert_eq!(value("[str.]"), printed("[str.]"));
}

#[test]
fn a_format_spec_is_printed_back() {
    for spec in [
        "5", "<5", "*^6", "+05", ".3", "8.2", ">{w}.{p}", "?", "#?", "08x",
    ] {
        let source = format!("f\"{{x:{spec}}}\"");
        assert_eq!(value(&source), printed(&source));
    }
}

#[test]
fn a_spec_that_is_not_one_is_unsupported() {
    for spec in ["zz", ".", "5x5", "{w}{p}", "-"] {
        assert_fault(
            &format!("f() => f\"{{x:{spec}}}\""),
            FaultTag::UnsupportedFormat,
        );
    }
}
