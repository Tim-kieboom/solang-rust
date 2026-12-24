use super::*;

#[test]
fn unknown_ascii_char_is_invalid_token() {
    match lex_err("$") {
        TokenFaultKind::InvalidToken(raw) => assert_eq!(&*raw, "$"),
        other => panic!("wrong error: {other}"),
    }
}

#[test]
fn non_ascii_symbol_char_is_invalid_token() {
    assert!(matches!(lex_err("€"), TokenFaultKind::InvalidToken(_)));
}

#[test]
fn single_char_identifier_at_end_of_input() {
    assert_eq!(lex("x"), vec![id("x")]);
}

#[test]
fn simple_char() {
    assert_eq!(lex("'a'"), vec![T::Char('a')]);
}

#[test]
fn unicode_char() {
    assert_eq!(lex("'é'"), vec![T::Char('é')]);
}

#[test]
fn char_escapes() {
    assert_eq!(lex(r"'\n'"), vec![T::Char('\n')]);
    assert_eq!(lex(r"'\t'"), vec![T::Char('\t')]);
    assert_eq!(lex(r"'\\'"), vec![T::Char('\\')]);
    assert_eq!(lex(r"'\''"), vec![T::Char('\'')]);
}

#[test]
fn char_hex_escape() {
    assert_eq!(lex(r"'\x41'"), vec![T::Char('A')]);
    assert_eq!(lex(r"'é'"), vec![T::Char('é')]);
}

#[test]
fn unterminated_char_is_an_error() {
    assert!(matches!(
        lex_err("'\\n"),
        TokenFaultKind::ParseNumber(ParseError::UnterminatedChar)
    ));
}

#[test]
fn char_with_two_chars_is_an_error() {
    assert!(matches!(
        lex_err("'ab'"),
        TokenFaultKind::ParseNumber(ParseError::UnterminatedChar)
    ));
}

#[test]
fn unknown_char_escape_is_an_error() {
    assert!(matches!(
        lex_err(r"'\q'"),
        TokenFaultKind::ParseNumber(ParseError::UnknownEscapeInString('q'))
    ));
}

#[test]
fn simple_string() {
    assert_eq!(lex(r#""hello""#), vec![str_lit("hello")]);
}

#[test]
fn empty_string() {
    assert_eq!(lex(r#""""#), vec![str_lit("")]);
}

#[test]
fn string_with_spaces_and_symbols() {
    assert_eq!(lex(r#""a + b // c""#), vec![str_lit("a + b // c")]);
}

#[test]
fn string_escapes() {
    assert_eq!(lex(r#""a\nb""#), vec![str_lit("a\nb")]);
    assert_eq!(lex(r#""q\"q""#), vec![str_lit("q\"q")]);
    assert_eq!(lex(r#""\\""#), vec![str_lit("\\")]);
}

#[test]
fn string_hex_escapes() {
    assert_eq!(lex(r#""\x41é""#), vec![str_lit("Aé")]);
    assert_eq!(lex(r#""\u{1F600}""#), vec![str_lit("😀")]);
    assert_eq!(lex(r#""\0""#), vec![str_lit("\0")]);
}

#[test]
fn string_followed_by_token() {
    assert_eq!(lex(r#""a" b"#), vec![str_lit("a"), id("b")]);
}

#[test]
fn two_strings_in_a_row() {
    assert_eq!(lex(r#""a" "b""#), vec![str_lit("a"), str_lit("b")]);
}

#[test]
fn unterminated_string_is_an_error() {
    assert!(matches!(
        lex_err(r#""abc"#),
        TokenFaultKind::ParseNumber(ParseError::UnterminatedString)
    ));
}

#[test]
fn unknown_string_escape_is_an_error() {
    assert!(matches!(
        lex_err(r#""\q""#),
        TokenFaultKind::ParseNumber(ParseError::UnknownEscapeInString('q'))
    ));
}

#[test]
fn invalid_hex_digit_in_escape_is_an_error() {
    assert!(matches!(
        lex_err(r#""\xZZ""#),
        TokenFaultKind::ParseNumber(ParseError::UnknownEscapeInString('Z'))
    ));
}

#[test]
fn surrogate_escape_is_an_error() {
    assert!(matches!(
        lex_err(r#""\u{d800}""#),
        TokenFaultKind::ParseNumber(ParseError::BadUnicodeEscape)
    ));
}

#[test]
fn truncated_hex_escape_is_an_error() {
    let res = lex_err(r#""\x4"#);
    assert!(
        matches!(
            res,
            TokenFaultKind::ParseNumber(ParseError::UnterminatedString)
        ),
        "{:?}",
        res
    );
}

#[test]
fn function_call_with_string_argument() {
    assert_eq!(
        lex(r#"print("hi", 'c')"#),
        vec![
            id("print"),
            T::Symbol("("),
            str_lit("hi"),
            T::Symbol(","),
            T::Char('c'),
            T::Symbol(")"),
        ]
    );
}

#[test]
fn an_unterminated_string_is_one_fault_and_the_lexer_still_ends() {
    let mut lexer = TestLexer::new(b"a \"never closed");
    let mut count = 0;
    loop {
        let token = lexer.next();
        count += 1;
        assert!(count < 100, "lexer does not terminate");
        if matches!(token.kind, TokenKind::EndFile) {
            break;
        }
    }
    assert_eq!(lexer.faults.len(), 1);
}

#[test]
fn removed_escapes_are_unknown() {
    for escape in ['a', 'b', 'f', 'v', 'U'] {
        let src = format!("\"\\{escape}\"");
        assert!(
            matches!(parse_error(&src), ParseError::UnknownEscapeInString(found) if found == escape),
            "{src}"
        );
    }
}

#[test]
fn hex_escape_above_7f_needs_a_byte_string() {
    assert!(matches!(
        parse_error(r#""\x80""#),
        ParseError::HexEscapeOutOfRange(0x80)
    ));
    assert!(matches!(
        parse_error(r"'\xFF'"),
        ParseError::HexEscapeOutOfRange(0xFF)
    ));
    assert_eq!(
        first_literal(r#"b"\xFF\x00A""#),
        crate::token::Literal::Bytes(vec![0xFF, 0, b'A'].into())
    );
}

#[test]
fn malformed_unicode_escapes_are_faults() {
    for src in [
        r#""\u0041""#,
        r#""\u{}""#,
        r#""\u{1234567}""#,
        r#""\u{110000}""#,
    ] {
        assert!(
            matches!(parse_error(src), ParseError::BadUnicodeEscape),
            "{src}"
        );
    }
}

#[test]
fn byte_strings_are_ascii_only() {
    assert_eq!(
        first_literal(r#"b"hi""#),
        crate::token::Literal::Bytes(b"hi".to_vec().into())
    );
    assert!(matches!(
        parse_error(r#"b"é""#),
        ParseError::NonAsciiInByteString('é')
    ));
}

#[test]
fn raw_strings_have_no_escapes_and_count_hashes() {
    assert_eq!(lex(r#"r"a\nb""#), vec![str_lit("a\\nb")]);
    assert_eq!(lex(r###"r#"say "hi""#"###), vec![str_lit("say \"hi\"")]);
    assert_eq!(lex(r###"r##"a"#b"##"###), vec![str_lit("a\"#b")]);
    assert_eq!(
        first_literal(r#"br"\n""#),
        crate::token::Literal::Bytes(b"\\n".to_vec().into())
    );
    // `r` without a quote is an identifier
    assert_eq!(lex("r + b"), vec![id("r"), T::Symbol("+"), id("b")]);
    assert_eq!(lex("r#x"), vec![id("r"), T::Symbol("#"), id("x")]);
}

#[test]
fn format_strings_keep_their_raw_body() {
    use crate::token::{Literal, StringKind};
    let body = |src: &str| match first_literal(src) {
        Literal::String(string) => (string.kind, string.str.to_string()),
        other => panic!("{src}: {other:?}"),
    };

    assert_eq!(
        body(r#"f"a {x} b""#),
        (StringKind::Format, "a {x} b".to_string())
    );
    assert_eq!(
        body(r#"fstr"{x:?}""#),
        (StringKind::FormatArgs, "{x:?}".to_string())
    );
    assert_eq!(
        body(r#"f"{{ok}}""#),
        (StringKind::Format, "{{ok}}".to_string())
    );
    // a string inside a placeholder may hold a quote and braces
    assert_eq!(body(r#"f"{pick("a}\"b")} end""#).0, StringKind::Format);
    assert_eq!(lex(r#"f"{a}" x"#).len(), 2);
    // `f` alone is an identifier
    assert_eq!(
        lex("f(x)"),
        vec![id("f"), T::Symbol("("), id("x"), T::Symbol(")")]
    );
}

#[test]
fn a_backslash_at_the_end_of_a_line_joins_the_lines() {
    assert_eq!(lex("\"ab\\\n    cd\""), vec![str_lit("abcd")]);
    assert_eq!(lex("\"a\nb\""), vec![str_lit("a\nb")]);
}

#[test]
fn an_unterminated_string_resumes_at_the_next_line_in_column_zero() {
    let mut lexer = TestLexer::new("x = \"oops\n    indented\nnext := 1".as_bytes());
    lexer.next(); // x
    lexer.next(); // =
    lexer.next(); // the broken string
    assert_eq!(lexer.faults.len(), 1);
    let after = lexer.next();
    assert_eq!(simplify(&after.kind), id("next"));
}

#[test]
fn lifetimes_and_chars_are_told_apart() {
    use crate::token::TokenKind;
    let kind = |src: &str| TestLexer::new(src.as_bytes()).next().kind;
    assert!(matches!(kind("'a"), TokenKind::Lifetime(name) if name.as_str() == "a"));
    assert!(matches!(kind("'static"), TokenKind::Lifetime(name) if name.as_str() == "static"));
    assert!(matches!(kind("'_ "), TokenKind::Lifetime(name) if name.as_str() == "_"));
    assert_eq!(lex("'a'"), vec![T::Char('a')]);
    assert_eq!(lex("'_'"), vec![T::Char('_')]);
    assert_eq!(lex("'\\n'"), vec![T::Char('\n')]);
    assert_eq!(lex("&'a mut").len(), 3);
    assert_eq!(
        lex("'outer: for"),
        vec![
            T::Lifetime("outer".to_string()),
            T::Symbol(":"),
            T::Keyword("for")
        ]
    );
}

#[test]
fn a_byte_order_mark_at_the_start_is_skipped() {
    assert_eq!(lex("\u{FEFF}x"), vec![id("x")]);
    assert!(all_faults("\u{FEFF}x".as_bytes()).is_empty());
}

#[test]
fn invalid_utf8_is_one_fault() {
    let faults = all_faults(b"ab\n\xFF\xFEcd");
    let invalid = faults
        .iter()
        .filter(|(kind, _)| matches!(kind, TokenFaultKind::InvalidUtf8))
        .count();
    assert_eq!(invalid, 1);
}

#[test]
fn invalid_utf8_after_a_word_or_a_number_does_not_hang_the_lexer() {
    for source in [
        &b"ab\xFF"[..],
        b"x1\xFF y",
        b"1\xFF",
        b"0x1\xFF",
        b"'a\xFF",
        b"\"s\xFF",
    ] {
        assert!(finishes(source), "the lexer hangs on {source:?}");
    }
}

#[test]
fn a_fault_is_not_reported_twice_after_an_unterminated_string_rewinds() {
    let faults = all_faults(b"\"oops\n\0\nnext");
    let nul = faults
        .iter()
        .filter(|(kind, _)| matches!(kind, TokenFaultKind::NulInSource))
        .count();
    assert_eq!(nul, 1);
}

#[test]
fn a_hex_escape_stops_at_the_closing_quote() {
    // `"\x" b`: one fault for the escape, and the string still ends at its quote, so `b` is lexed after it
    let faults = lex_faults(r#""\x" b"#);
    assert_eq!(faults.len(), 1);
    assert!(matches!(
        faults[0].kind,
        TokenFaultKind::ParseNumber(ParseError::UnexpectedEndEscapeInString)
    ));
}

#[test]
fn a_raw_newline_inside_a_char_literal_is_counted() {
    // the literal holds a line break; `c` is on line 3
    assert_eq!(line_of_last_ident("'\n'\nc"), 3);
}

#[test]
fn a_line_break_where_the_closing_quote_of_a_char_belongs_is_counted() {
    // `'a` and then a line break where the closing quote belongs
    assert_eq!(line_of_last_ident("'a\nc"), 2);
}

#[test]
fn a_raw_newline_inside_a_hex_escape_is_counted() {
    assert_eq!(line_of_last_ident("\"\\x\n\"\nc"), 3);
}

#[test]
fn a_raw_newline_inside_a_unicode_escape_is_counted() {
    assert_eq!(line_of_last_ident("\"\\u{\n\"\nc"), 3);
}

#[test]
fn an_overlong_or_truncated_utf8_sequence_is_not_a_character() {
    // `C0 80` is an overlong NUL, `E2 82` a euro sign cut short: both are invalid UTF-8, never a character
    for source in [&b"a \xC0\x80 b"[..], &b"a \xE2\x82"[..]] as [&'static [u8]; 2] {
        let faults = all_faults(source);
        assert!(
            faults
                .iter()
                .any(|(kind, _)| matches!(kind, TokenFaultKind::InvalidUtf8)),
            "{source:?}: {faults:?}"
        );
        assert!(finishes(source));
    }
}
