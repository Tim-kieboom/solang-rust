use super::*;

#[test]
fn two_dots_are_one_range_symbol() {
    assert_eq!(lex(".."), vec![T::Symbol("..")]);
}

#[test]
fn dot_dot_equals_is_one_inclusive_range_symbol() {
    assert_eq!(lex("..="), vec![T::Symbol("..=")]);
}

#[test]
fn three_dots_are_one_symbol() {
    assert_eq!(lex("..."), vec![T::Symbol("...")]);
}

#[test]
fn identifier_may_contain_digits_and_underscores() {
    assert_eq!(lex("_a1_b2"), vec![id("_a1_b2")]);
}

#[test]
fn unsigned_integer() {
    assert_eq!(lex("42"), vec![T::Uint(42)]);
}

#[test]
fn zero() {
    assert_eq!(lex("0"), vec![T::Uint(0)]);
}

#[test]
fn minus_before_number_is_a_symbol_and_an_unsigned_literal() {
    assert_eq!(lex("-7"), vec![T::Symbol("-"), T::Uint(7)]);
}

#[test]
fn float_with_fraction() {
    assert_eq!(lex("3.25"), vec![T::Float(3.25)]);
}

#[test]
fn minus_before_float_is_a_symbol_and_a_float() {
    assert_eq!(lex("-1.5"), vec![T::Symbol("-"), T::Float(1.5)]);
}

#[test]
fn a_leading_dot_is_never_part_of_a_number() {
    assert_eq!(lex(".5"), vec![T::Symbol("."), T::Uint(5)]);
}

#[test]
fn minus_before_a_leading_dot_is_two_symbols_and_a_number() {
    assert_eq!(lex("-.5"), vec![T::Symbol("-"), T::Symbol("."), T::Uint(5)]);
}

#[test]
fn max_u64_is_accepted() {
    assert_eq!(
        lex("18446744073709551615"),
        vec![T::Uint(u128::from(u64::MAX))]
    );
}

#[test]
fn u128_overflow_is_an_error() {
    let result = lex_err("340282366920938463463374607431768211456");
    assert!(
        matches!(result, TokenFaultKind::ParseNumber(ParseError::Int(_))),
        "{:?}",
        result
    );
}

#[test]
fn two_dots_in_number_is_an_error() {
    assert!(matches!(
        lex_err("1.2.3"),
        TokenFaultKind::ParseNumber(ParseError::MoreThanOneDot)
    ));
}

#[test]
fn trailing_dot_is_not_part_of_the_number() {
    assert_eq!(lex("1."), vec![T::Uint(1), T::Symbol(".")]);
}

#[test]
fn integer_range_is_number_range_number() {
    assert_eq!(lex("1..3"), vec![T::Uint(1), T::Symbol(".."), T::Uint(3)]);
}

#[test]
fn inclusive_integer_range() {
    assert_eq!(lex("0..=9"), vec![T::Uint(0), T::Symbol("..="), T::Uint(9)]);
}

#[test]
fn float_range() {
    assert_eq!(
        lex("1.5..2.5"),
        vec![T::Float(1.5), T::Symbol(".."), T::Float(2.5)]
    );
}

#[test]
fn open_ranges() {
    assert_eq!(lex("..5"), vec![T::Symbol(".."), T::Uint(5)]);
    assert_eq!(lex("5.."), vec![T::Uint(5), T::Symbol("..")]);
}

#[test]
fn method_call_on_integer_literal() {
    assert_eq!(lex("1.max"), vec![T::Uint(1), T::Symbol("."), id("max")]);
}

#[test]
fn minus_before_non_number_is_a_symbol() {
    assert_eq!(lex("-a"), vec![T::Symbol("-"), id("a")]);
}

#[test]
fn minus_with_space_before_number_is_a_symbol() {
    assert_eq!(lex("- 1"), vec![T::Symbol("-"), T::Uint(1)]);
}

#[test]
fn plus_minus_literal_is_three_tokens() {
    assert_eq!(
        lex("a+-1"),
        vec![id("a"), T::Symbol("+"), T::Symbol("-"), T::Uint(1)]
    );
}

#[test]
fn numbers_separated_by_comma() {
    assert_eq!(lex("1,2"), vec![T::Uint(1), T::Symbol(","), T::Uint(2)]);
}

#[test]
fn lone_minus_at_end_is_a_symbol() {
    assert_eq!(lex("-"), vec![T::Symbol("-")]);
}

#[test]
fn hex_binary_and_octal_numbers() {
    assert_eq!(lex("0xFF"), vec![T::Uint(255)]);
    assert_eq!(lex("0x1f_ff"), vec![T::Uint(0x1fff)]);
    assert_eq!(lex("0b1010"), vec![T::Uint(10)]);
    assert_eq!(lex("0o17"), vec![T::Uint(15)]);
    assert_eq!(lex("0"), vec![T::Uint(0)]);
    assert_eq!(
        lex("0x1..0x3"),
        vec![T::Uint(1), T::Symbol(".."), T::Uint(3)]
    );
}

#[test]
fn bad_prefixed_numbers_are_errors() {
    assert!(matches!(
        lex_err("0x"),
        TokenFaultKind::ParseNumber(ParseError::NoDigitsAfterPrefix)
    ));
    assert!(matches!(
        lex_err("0b12"),
        TokenFaultKind::ParseNumber(ParseError::Int(_))
    ));
    assert!(matches!(
        lex_err("0xZZ"),
        TokenFaultKind::ParseNumber(ParseError::NoDigitsAfterPrefix)
    ));
}

#[test]
fn underscores_separate_digits() {
    assert_eq!(lex("1_000_000"), vec![T::Uint(1_000_000)]);
    assert_eq!(lex("1_0.5"), vec![T::Float(10.5)]);
    // a trailing `_` is not part of the number
    assert_eq!(lex("1_"), vec![T::Uint(1), id("_")]);
}

#[test]
fn exponents_make_floats() {
    assert_eq!(lex("1e3"), vec![T::Float(1000.0)]);
    assert_eq!(lex("2.5E-2"), vec![T::Float(0.025)]);
    assert_eq!(lex("1e+2"), vec![T::Float(100.0)]);
    // no digit after the `e`: the letters are a suffix, and `e` is not one
    assert!(matches!(
        lex_err("1e"),
        TokenFaultKind::ParseNumber(ParseError::BadSuffix(_))
    ));
    assert!(matches!(
        lex_err("1else"),
        TokenFaultKind::ParseNumber(ParseError::BadSuffix(_))
    ));
}

#[test]
fn a_dot_after_an_operand_is_a_member_access_not_a_float() {
    assert_eq!(lex("t.0"), vec![id("t"), T::Symbol("."), T::Uint(0)]);
    assert_eq!(
        lex("a[0].1"),
        vec![
            id("a"),
            T::Symbol("["),
            T::Uint(0),
            T::Symbol("]"),
            T::Symbol("."),
            T::Uint(1)
        ]
    );
    assert_eq!(
        lex("f().2"),
        vec![
            id("f"),
            T::Symbol("("),
            T::Symbol(")"),
            T::Symbol("."),
            T::Uint(2)
        ]
    );
    // a leading-dot float elsewhere is still a float
    assert_eq!(
        lex("x = .5"),
        vec![id("x"), T::Symbol("="), T::Symbol("."), T::Uint(5)]
    );
    assert_eq!(
        lex("(.5)"),
        vec![T::Symbol("("), T::Symbol("."), T::Uint(5), T::Symbol(")")]
    );
}

#[test]
fn numbers_take_a_type_suffix() {
    let suffixed = |text: &str| T::Suffixed(text.to_string());

    assert_eq!(lex("1u8"), vec![suffixed("1u8")]);
    assert_eq!(lex("1_000_u32"), vec![suffixed("1000u32")]);
    assert_eq!(lex("2.5f32"), vec![suffixed("2.5f32")]);
    assert_eq!(lex("0xFF_u8"), vec![suffixed("255u8")]);
    assert_eq!(lex("0xFFi64"), vec![suffixed("255i64")]);
    assert_eq!(lex("7u128"), vec![suffixed("7u128")]);
}

#[test]
fn hex_digits_win_over_a_suffix_that_looks_like_digits() {
    assert_eq!(lex("0x1f32"), vec![T::Uint(0x1f32)]);
}

#[test]
fn bad_suffixes_are_errors() {
    for src in ["1bool", "2.5u8", "0b1f32", "1_none", "5in"] {
        assert!(
            matches!(
                lex_err(src),
                TokenFaultKind::ParseNumber(ParseError::BadSuffix(_))
            ),
            "{src}"
        );
    }
}
