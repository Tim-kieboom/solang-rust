use super::*;

#[test]
fn magnitude_of_i64_min_is_an_unsigned_literal() {
    // the parser folds the `-` into the literal, so the lexer only has to accept the magnitude
    assert_eq!(
        lex("-9223372036854775808"),
        vec![T::Symbol("-"), T::Uint(9223372036854775808)]
    );
}

#[test]
fn subtraction_without_spaces_is_three_tokens() {
    assert_eq!(lex("a-1"), vec![id("a"), T::Symbol("-"), T::Uint(1)]);
}

#[test]
fn lone_quote_at_end_is_an_error() {
    assert!(matches!(
        lex_err("'"),
        TokenFaultKind::ParseNumber(ParseError::UnterminatedChar)
    ));
}

#[test]
fn realistic_statement() {
    assert_eq!(
        lex("if x >= 10 { y += 1 }"),
        vec![
            T::Keyword("if"),
            id("x"),
            T::Symbol(">="),
            T::Uint(10),
            T::Symbol("{"),
            id("y"),
            T::Symbol("+="),
            T::Uint(1),
            T::Symbol("}"),
        ]
    );
}

#[test]
fn a_lexical_error_becomes_an_invalid_token_and_lexing_continues() {
    let mut lexer = TestLexer::new(b"a $ b");
    let kinds: Vec<_> = (0..4).map(|_| lexer.next().kind).collect();

    assert!(matches!(kinds[0], TokenKind::Ident(_)));
    assert!(
        matches!(kinds[1], TokenKind::Invalid('$')),
        "{:?}",
        kinds[1]
    );
    assert!(matches!(kinds[2], TokenKind::Ident(_)));
    assert!(matches!(kinds[3], TokenKind::EndFile));
    assert_eq!(lexer.faults.len(), 1);
}

#[test]
fn lexer_always_terminates_on_garbage() {
    for src in [
        "\"",
        "'",
        "'ab",
        "1.2.3",
        "\\",
        "$$$",
        "\u{0}",
        "/*",
        "a\"\\x",
        "\"\\u{110000}\"",
    ] {
        let mut lexer = TestLexer::new(src.as_bytes());
        let mut done = false;
        for _ in 0..1000 {
            if matches!(lexer.next().kind, TokenKind::EndFile) {
                done = true;
                break;
            }
        }
        assert!(done, "lexer did not terminate for {src:?}");
    }
}

#[test]
fn a_tuple_field_must_stay_on_the_line_of_its_operand() {
    // `.` is always a symbol; the parser decides what a leading `.` on a new line means
    assert_eq!(lex("b\n.0"), vec![id("b"), T::Symbol("."), T::Uint(0)]);
}

#[test]
fn bidi_controls_are_a_warning_in_text_and_a_fault_outside() {
    use utils::fault::FaultMode;
    let in_comment = all_faults("// a \u{202E} b\nx".as_bytes());
    assert!(matches!(
        in_comment.as_slice(),
        [(TokenFaultKind::BidiControl(0x202E), FaultMode::Warning)]
    ));

    let in_string = all_faults("\"a\u{2067}b\"".as_bytes());
    assert!(matches!(
        in_string.as_slice(),
        [(TokenFaultKind::BidiControl(0x2067), FaultMode::Warning)]
    ));

    let outside = all_faults("a \u{202E} b".as_bytes());
    assert!(outside.iter().any(
        |(kind, mode)| matches!(kind, TokenFaultKind::BidiControl(_))
            && matches!(mode, FaultMode::Error)
    ));
}
