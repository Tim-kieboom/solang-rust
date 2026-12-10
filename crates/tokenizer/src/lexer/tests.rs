use utils::{collections::shared_str::SharedStrFactory, span::FileId};

use crate::{
    error::{ParseError, TokenFaultKind},
    lexer::Lexer,
    token::{Literal, TokenKind},
};

/// Compact, comparable view of a token.
#[derive(Debug, PartialEq)]
enum T {
    Symbol(&'static str),
    Keyword(&'static str),
    InternalType(&'static str),
    Ident(String),
    Int(i64),
    Uint(u64),
    Float(f64),
    Char(char),
    Str(String),
    EndLine,
}

fn id(name: &str) -> T {
    T::Ident(name.to_string())
}

fn str_lit(value: &str) -> T {
    T::Str(value.to_string())
}

fn simplify(kind: &TokenKind) -> T {
    match kind {
        TokenKind::Symbol(s) => T::Symbol(s.as_str()),
        TokenKind::Keyword(k) => T::Keyword(k.as_str()),
        TokenKind::InternalType(ty) => T::InternalType(ty.as_str()),
        TokenKind::Ident(i) => T::Ident(i.str.to_string()),
        TokenKind::EndLine => T::EndLine,
        TokenKind::Literal(Literal::Int(v)) => T::Int(*v),
        TokenKind::Literal(Literal::Uint(v)) => T::Uint(*v),
        TokenKind::Literal(Literal::Float(v)) => T::Float(*v),
        TokenKind::Literal(Literal::Char(v)) => T::Char(*v),
        TokenKind::Literal(Literal::String(s)) => T::Str(s.str.to_string()),
        other => panic!("unexpected token kind in test: {other:?}"),
    }
}

/// Lex everything, returning tokens up to (excluding) EndFile, or the first error.
fn try_lex(src: &str) -> Result<Vec<T>, TokenFaultKind> {
    let mut lexer = Lexer::new(src.as_bytes(), FileId::ERROR);
    let mut out = Vec::new();
    // guard against infinite loops in a broken lexer
    for _ in 0..10_000 {
        match lexer.next(&mut SharedStrFactory::new()) {
            Ok(token) => match token.kind {
                TokenKind::EndFile => return Ok(out),
                ref kind => out.push(simplify(kind)),
            },
            Err(err) => return Err(err.kind),
        }
    }
    panic!("lexer did not terminate for {src:?}");
}

fn lex(src: &str) -> Vec<T> {
    match try_lex(src) {
        Ok(tokens) => tokens,
        Err(err) => panic!("lexing {src:?} failed: {err}"),
    }
}

fn lex_err(src: &str) -> TokenFaultKind {
    match try_lex(src) {
        Ok(tokens) => panic!("expected error for {src:?}, got {tokens:?}"),
        Err(err) => err,
    }
}

// ---------- symbols ----------

#[test]
fn every_symbol_lexes_to_itself() {
    use crate::token::symbol::Symbol;

    for symbol in Symbol::STRING_VALUES {
        let tokens = lex(symbol);

        assert_eq!(tokens, vec![T::Symbol(symbol)], "symbol {symbol:?}");
    }
}

#[test]
fn symbols_use_longest_match() {
    assert_eq!(lex("<<="), vec![T::Symbol("<<=")]);
    assert_eq!(lex(">>="), vec![T::Symbol(">>=")]);
    assert_eq!(lex("..."), vec![T::Symbol("...")]);
    assert_eq!(lex("<<"), vec![T::Symbol("<<")]);
    assert_eq!(lex("<="), vec![T::Symbol("<=")]);
}

#[test]
fn adjacent_symbols_split_at_longest_boundary() {
    assert_eq!(lex("<<<"), vec![T::Symbol("<<"), T::Symbol("<")]);
    assert_eq!(lex("==="), vec![T::Symbol("=="), T::Symbol("=")]);
    assert_eq!(lex("()"), vec![T::Symbol("("), T::Symbol(")")]);
    assert_eq!(lex("&&&"), vec![T::Symbol("&&"), T::Symbol("&")]);
}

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
fn symbols_are_separated_by_whitespace() {
    assert_eq!(lex("a = b"), vec![id("a"), T::Symbol("="), id("b")]);
}

#[test]
fn declare_and_assign_are_distinct() {
    assert_eq!(lex("x := 1"), vec![id("x"), T::Symbol(":="), T::Uint(1)]);
    assert_eq!(lex("x = 1"), vec![id("x"), T::Symbol("="), T::Uint(1)]);
}

#[test]
fn unknown_ascii_char_is_invalid_token() {
    match lex_err("@") {
        TokenFaultKind::InvalidToken(raw) => assert_eq!(&*raw, "@"),
        other => panic!("wrong error: {other}"),
    }
}

#[test]
fn non_ascii_symbol_char_is_invalid_token() {
    assert!(matches!(lex_err("€"), TokenFaultKind::InvalidToken(_)));
}

// ---------- identifiers & keywords ----------

#[test]
fn identifier_is_lexed() {
    assert_eq!(lex("foo"), vec![id("foo")]);
}

#[test]
fn identifier_may_contain_digits_and_underscores() {
    assert_eq!(lex("_a1_b2"), vec![id("_a1_b2")]);
}

#[test]
fn identifier_may_be_unicode() {
    assert_eq!(lex("héllo"), vec![id("héllo")]);
}

#[test]
fn keywords_are_recognised() {
    assert_eq!(
        lex("for if true false"),
        vec![
            T::Keyword("for"),
            T::Keyword("if"),
            T::Keyword("true"),
            T::Keyword("false")
        ]
    );
}

#[test]
fn identifier_with_keyword_prefix_is_an_identifier() {
    assert_eq!(lex("format iffy"), vec![id("format"), id("iffy")]);
}

#[test]
fn identifier_stops_at_symbol() {
    assert_eq!(lex("a+b"), vec![id("a"), T::Symbol("+"), id("b")]);
}

#[test]
fn single_char_identifier_at_end_of_input() {
    assert_eq!(lex("x"), vec![id("x")]);
}

#[test]
fn every_internal_type_lexes_to_internal_type_token() {
    use crate::token::internal_type::InternalType;

    for name in InternalType::STRING_VALUES {
        assert_eq!(lex(name), vec![T::InternalType(name)], "type {name:?}");
    }
}

#[test]
fn internal_type_name_prefix_is_an_identifier() {
    assert_eq!(
        lex("u8x u16_ boolean"),
        vec![id("u8x"), id("u16_"), id("boolean")]
    );
}

#[test]
fn internal_type_in_parameter_list() {
    assert_eq!(
        lex("a u8, b bool"),
        vec![
            id("a"),
            T::InternalType("u8"),
            T::Symbol(","),
            id("b"),
            T::InternalType("bool")
        ]
    );
}

// ---------- numbers ----------

#[test]
fn unsigned_integer() {
    assert_eq!(lex("42"), vec![T::Uint(42)]);
}

#[test]
fn zero() {
    assert_eq!(lex("0"), vec![T::Uint(0)]);
}

#[test]
fn negative_integer_is_signed() {
    assert_eq!(lex("-7"), vec![T::Int(-7)]);
}

#[test]
fn float_with_fraction() {
    assert_eq!(lex("3.25"), vec![T::Float(3.25)]);
}

#[test]
fn negative_float() {
    assert_eq!(lex("-1.5"), vec![T::Float(-1.5)]);
}

#[test]
fn float_starting_with_dot() {
    assert_eq!(lex(".5"), vec![T::Float(0.5)]);
}

#[test]
fn negative_float_starting_with_dot() {
    assert_eq!(lex("-.5"), vec![T::Float(-0.5)]);
}

#[test]
fn max_u64_is_accepted() {
    assert_eq!(lex("18446744073709551615"), vec![T::Uint(u64::MAX)]);
}

#[test]
fn u64_overflow_is_an_error() {
    let result = lex_err("18446744073709551616");
    assert!(
        matches!(result, TokenFaultKind::ParseNumber(ParseError::Int(_))),
        "{:?}",
        result
    );
}

#[test]
fn i64_min_is_accepted() {
    assert_eq!(lex("-9223372036854775808"), vec![T::Int(i64::MIN)]);
}

#[test]
fn two_dots_in_number_is_an_error() {
    assert!(matches!(
        lex_err("1.2.3"),
        TokenFaultKind::ParseNumber(ParseError::MoreThenOneDot)
    ));
}

#[test]
fn trailing_dot_in_number_is_an_error() {
    assert!(matches!(
        lex_err("1."),
        TokenFaultKind::ParseNumber(ParseError::NoDigitAfterDot)
    ));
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
fn subtraction_without_spaces_lexes_as_negative_literal() {
    // documents current behavior: `a-1` is `a` followed by the literal `-1`
    assert_eq!(lex("a-1"), vec![id("a"), T::Int(-1)]);
}

#[test]
fn numbers_separated_by_comma() {
    assert_eq!(lex("1,2"), vec![T::Uint(1), T::Symbol(","), T::Uint(2)]);
}

#[test]
fn lone_minus_at_end_is_a_symbol() {
    assert_eq!(lex("-"), vec![T::Symbol("-")]);
}

// ---------- chars ----------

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
        lex_err("'a"),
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
fn lone_quote_at_end_is_an_error() {
    assert!(matches!(
        lex_err("'"),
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

// ---------- strings ----------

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
    assert_eq!(lex(r#""\U0001F600""#), vec![str_lit("😀")]);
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
        lex_err(r#""\ud800""#),
        TokenFaultKind::ParseNumber(ParseError::InvalidEscapeInString(0xd800))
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

// ---------- whitespace, newlines, comments ----------

#[test]
fn empty_input_yields_no_tokens() {
    assert_eq!(lex(""), vec![]);
}

#[test]
fn whitespace_only_input_yields_no_tokens() {
    assert_eq!(lex("   \t "), vec![]);
}

#[test]
fn newline_produces_single_endline_token() {
    assert_eq!(lex("a\nb"), vec![id("a"), T::EndLine, id("b")]);
}

#[test]
fn consecutive_newlines_collapse_into_one_endline() {
    assert_eq!(lex("a\n\n\nb"), vec![id("a"), T::EndLine, id("b")]);
}

#[test]
fn crlf_is_a_single_endline() {
    assert_eq!(lex("a\r\nb"), vec![id("a"), T::EndLine, id("b")]);
}

#[test]
fn indentation_after_newline_is_skipped() {
    assert_eq!(lex("a\n    b"), vec![id("a"), T::EndLine, id("b")]);
}

#[test]
fn line_comment_is_skipped() {
    assert_eq!(lex("a // comment\nb"), vec![id("a"), T::EndLine, id("b")]);
}

#[test]
fn line_comment_at_end_of_input() {
    assert_eq!(lex("a // comment"), vec![id("a")]);
}

#[test]
fn block_comment_is_skipped() {
    assert_eq!(lex("a /* hi */ b"), vec![id("a"), id("b")]);
}

#[test]
fn block_comment_spanning_lines() {
    assert_eq!(lex("a /* x\ny */ b"), vec![id("a"), id("b")]);
}

#[test]
fn unterminated_block_comment_ends_the_file() {
    assert_eq!(lex("a /* never closed"), vec![id("a")]);
}

#[test]
fn division_is_not_a_comment() {
    assert_eq!(lex("a / b"), vec![id("a"), T::Symbol("/"), id("b")]);
}

#[test]
fn divide_assign_is_not_a_comment() {
    assert_eq!(lex("a /= b"), vec![id("a"), T::Symbol("/="), id("b")]);
}

// ---------- mixed input & spans ----------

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
fn token_span_covers_the_symbol() {
    let mut lexer = Lexer::new(b"  <<=", FileId::ERROR);

    let token = lexer
        .next(&mut SharedStrFactory::new())
        .ok()
        .expect("token");

    assert_eq!(token.span.start.line, 1);
    assert_eq!(
        token.span.end.offset - token.span.start.offset,
        3,
        "{} - {}",
        token.span.end.offset,
        token.span.start.offset
    );
}

#[test]
fn token_after_newline_is_on_next_line() {
    let mut lexer = Lexer::new(b"a\nb", FileId::ERROR);
    let mut last = None;

    for _ in 0..4 {
        let token = lexer
            .next(&mut SharedStrFactory::new())
            .ok()
            .expect("token");
        if matches!(token.kind, TokenKind::EndFile) {
            break;
        }
        last = Some(token);
    }

    let last = last.expect("tokens");
    assert!(matches!(last.kind, TokenKind::Ident(_)));
    assert_eq!(last.span.start.line, 2);
}

#[test]
fn identical_identifiers_share_one_allocation() {
    let mut factory = SharedStrFactory::new();
    let mut lexer = Lexer::new(b"foo foo", FileId::ERROR);

    let first = lexer.next(&mut factory).ok().expect("token");
    let second = lexer.next(&mut factory).ok().expect("token");

    match (first.kind, second.kind) {
        (TokenKind::Ident(a), TokenKind::Ident(b)) => {
            assert!(std::sync::Arc::ptr_eq(&a.str, &b.str))
        }
        other => panic!("expected idents, got {other:?}"),
    }
}
