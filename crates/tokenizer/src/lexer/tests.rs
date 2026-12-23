use utils::{collections::shared_str::SharedStrFactory, span::FileId};

use crate::{
    error::{ParseError, TokenFault, TokenFaultKind},
    lexer::Lexer,
    token::{DocKind, Literal, Token, TokenKind},
};

struct TestLexer<'src> {
    factory: SharedStrFactory,
    faults: Vec<TokenFault>,
    lexer: Lexer<'src>,
}
impl<'src> TestLexer<'src> {
    fn new(source: &'src [u8]) -> Self {
        Self {
            factory: SharedStrFactory::new(),
            faults: vec![],
            lexer: Lexer::new(source, FileId::ERROR),
        }
    }

    fn next(&mut self) -> Token {
        self.lexer.next(&mut self.factory, &mut self.faults)
    }
}

/// Compact, comparable view of a token.
#[derive(Debug, PartialEq)]
enum T {
    Symbol(&'static str),
    Keyword(&'static str),
    InternalType(&'static str),
    Ident(String),
    Int(i64),
    Uint(u128),
    Float(f64),
    Char(char),
    Str(String),
    Suffixed(String),
    Lifetime(String),
    Doc(DocKind, String),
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
        TokenKind::Literal(Literal::Int(v)) => T::Int(*v),
        TokenKind::Literal(Literal::Uint(v)) => T::Uint(*v),
        TokenKind::Literal(Literal::Float(v)) => T::Float(*v),
        TokenKind::Literal(Literal::Char(v)) => T::Char(*v),
        TokenKind::Literal(literal @ Literal::Suffixed(_)) => T::Suffixed(literal.to_string()),
        TokenKind::Literal(Literal::String(s)) => T::Str(s.str.to_string()),
        TokenKind::Lifetime(name) => T::Lifetime(name.as_str().to_string()),
        TokenKind::DocComment(doc) => T::Doc(doc.kind, doc.text.to_string()),
        other => panic!("unexpected token kind in test: {other:?}"),
    }
}

/// Lex everything, returning each token (up to, excluding, EndFile) with its `nl_before` flag,
/// or the first lexical error.
fn try_lex_flags(src: &str) -> Result<Vec<(T, bool)>, TokenFaultKind> {
    let mut lexer = TestLexer::new(src.as_bytes());
    let mut out = Vec::new();
    // guard against infinite loops in a broken lexer
    for _ in 0..10_000 {
        let token = lexer.next();
        if let Some(fault) = lexer.faults.pop() {
            return Err(fault.kind);
        }

        match token.kind {
            TokenKind::EndFile => return Ok(out),
            ref kind => out.push((simplify(kind), token.nl_before)),
        }
    }
    panic!("lexer did not terminate for {src:?}");
}

/// Lex everything, returning tokens up to (excluding) EndFile, or the first error.
fn try_lex(src: &str) -> Result<Vec<T>, TokenFaultKind> {
    Ok(try_lex_flags(src)?.into_iter().map(|(t, _)| t).collect())
}

fn lex(src: &str) -> Vec<T> {
    match try_lex(src) {
        Ok(tokens) => tokens,
        Err(err) => panic!("lexing {src:?} failed: {err}"),
    }
}

/// Which tokens of `src` have a newline before them (by token index).
fn nl_flags(src: &str) -> Vec<bool> {
    try_lex_flags(src)
        .unwrap_or_else(|err| panic!("lexing {src:?} failed: {err}"))
        .into_iter()
        .map(|(_, nl)| nl)
        .collect()
}

/// Every fault of `src`, in the order they were reported.
fn lex_faults(src: &str) -> Vec<crate::error::TokenFault> {
    let mut lexer = TestLexer::new(src.as_bytes());
    for _ in 0..10_000 {
        if matches!(lexer.next().kind, TokenKind::EndFile) {
            return lexer.faults;
        }
    }
    panic!("lexer did not terminate for {src:?}");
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
    match lex_err("$") {
        TokenFaultKind::InvalidToken(raw) => assert_eq!(&*raw, "$"),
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
fn a_non_ascii_letter_inside_an_identifier_is_a_fault() {
    assert!(matches!(
        lex_err("héllo"),
        TokenFaultKind::NonAsciiIdentifier('é')
    ));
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
fn magnitude_of_i64_min_is_an_unsigned_literal() {
    // the parser folds the `-` into the literal, so the lexer only has to accept the magnitude
    assert_eq!(
        lex("-9223372036854775808"),
        vec![T::Symbol("-"), T::Uint(9223372036854775808)]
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
fn subtraction_without_spaces_is_three_tokens() {
    assert_eq!(lex("a-1"), vec![id("a"), T::Symbol("-"), T::Uint(1)]);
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
fn newline_sets_nl_before_on_the_next_token() {
    assert_eq!(lex("a\nb"), vec![id("a"), id("b")]);
    assert_eq!(nl_flags("a\nb"), vec![false, true]);
}

#[test]
fn first_token_has_no_nl_before() {
    assert_eq!(nl_flags("a b"), vec![false, false]);
}

#[test]
fn leading_newlines_set_nl_before_on_the_first_token() {
    assert_eq!(nl_flags("\n\na"), vec![true]);
}

#[test]
fn consecutive_newlines_are_one_flag() {
    assert_eq!(nl_flags("a\n\n\nb"), vec![false, true]);
}

#[test]
fn crlf_sets_nl_before() {
    assert_eq!(nl_flags("a\r\nb"), vec![false, true]);
}

#[test]
fn lone_cr_still_ends_the_line_but_is_a_fault() {
    let mut lexer = TestLexer::new(b"a\rb");
    lexer.next();
    assert!(lexer.next().nl_before);
    assert!(
        matches!(lexer.faults.as_slice(), [fault] if matches!(fault.kind, TokenFaultKind::BareCarriageReturn))
    );
}

#[test]
fn indentation_after_newline_is_skipped() {
    assert_eq!(lex("a\n    b"), vec![id("a"), id("b")]);
    assert_eq!(nl_flags("a\n    b"), vec![false, true]);
}

#[test]
fn only_the_token_after_the_newline_is_flagged() {
    assert_eq!(nl_flags("a b\nc d"), vec![false, false, true, false]);
}

#[test]
fn line_comment_is_skipped() {
    assert_eq!(lex("a // comment\nb"), vec![id("a"), id("b")]);
    assert_eq!(nl_flags("a // comment\nb"), vec![false, true]);
}

#[test]
fn line_comment_without_newline_does_not_flag() {
    assert_eq!(nl_flags("a // c"), vec![false]);
}

#[test]
fn comment_only_lines_between_tokens_are_one_flag() {
    assert_eq!(nl_flags("a\n// one\n// two\nb"), vec![false, true]);
}

#[test]
fn newline_at_end_of_file_flags_nothing_but_endfile() {
    let mut lexer = TestLexer::new(b"a\n");
    let a = lexer.next();
    let end = lexer.next();
    assert!(matches!(a.kind, TokenKind::Ident(_)));
    assert!(matches!(end.kind, TokenKind::EndFile));
    assert!(end.nl_before, "EndFile after a newline has nl_before");
}

#[test]
fn endfile_without_trailing_newline_has_no_nl_before() {
    let mut lexer = TestLexer::new(b"a");
    lexer.next();
    assert!(!lexer.next().nl_before);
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
fn block_comment_on_one_line_does_not_flag() {
    assert_eq!(nl_flags("a /* hi */ b"), vec![false, false]);
}

#[test]
fn block_comment_spanning_lines_counts_as_a_newline() {
    assert_eq!(lex("a /* x\ny */ b"), vec![id("a"), id("b")]);
    assert_eq!(nl_flags("a /* x\ny */ b"), vec![false, true]);
}

#[test]
fn block_comment_containing_slash_star_slash_is_not_closed_by_the_opener() {
    // `/*/` opens a comment, it does not close itself
    assert_eq!(lex("a /*/ b */ c"), vec![id("a"), id("c")]);
}

#[test]
fn lines_are_counted_inside_block_comments() {
    let mut lexer = TestLexer::new(b"/* a\nb\nc */ x");
    let token = lexer.next();
    assert!(matches!(token.kind, TokenKind::Ident(_)));
    assert_eq!(token.span.start.line, 3);
}

#[test]
fn crlf_counts_one_line() {
    let mut lexer = TestLexer::new(b"a\r\nb");
    lexer.next();
    assert_eq!(lexer.next().span.start.line, 2);
}

#[test]
fn an_unterminated_block_comment_is_a_fault_and_runs_to_the_end_of_the_file() {
    // GRAMMAR 1, O144
    for source in ["a /* never closed", "a /* x /* nested */ still open", "/*"] {
        assert!(matches!(
            lex_err(source),
            TokenFaultKind::ParseNumber(ParseError::UnterminatedComment)
        ));
    }
    assert_eq!(lex("a /* closed */ b"), vec![id("a"), id("b")]);
}

#[test]
fn an_unterminated_block_comment_is_reported_at_its_opening() {
    let faults = lex_faults("a\n  /* never closed\nb");

    assert_eq!(faults.len(), 1, "{faults:?}");
    let start = faults[0].span.start;
    assert_eq!((start.line, start.offset), (2, 2), "{:?}", faults[0].span);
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
    let mut lexer = TestLexer::new(b"  <<=");

    let token = lexer.next();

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
    let mut lexer = TestLexer::new(b"a\nb");
    let mut last = None;

    for _ in 0..4 {
        let token = lexer.next();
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
    let mut lexer = TestLexer::new(b"foo foo");

    let first = lexer.next();
    let second = lexer.next();

    match (first.kind, second.kind) {
        (TokenKind::Ident(a), TokenKind::Ident(b)) => {
            assert!(std::ptr::eq(&*a.str, &*b.str))
        }
        other => panic!("expected idents, got {other:?}"),
    }
}

// ---------- adjacency, faults as tokens ----------

#[test]
fn tokens_without_whitespace_touch() {
    let mut lexer = TestLexer::new(b"a<b");
    let a = lexer.next();
    let lt = lexer.next();
    let b = lexer.next();
    assert!(lt.touches(&a));
    assert!(b.touches(&lt));
}

#[test]
fn tokens_separated_by_whitespace_do_not_touch() {
    let mut lexer = TestLexer::new(b"a < b");
    let a = lexer.next();
    let lt = lexer.next();
    let b = lexer.next();
    assert!(!lt.touches(&a));
    assert!(!b.touches(&lt));
}

#[test]
fn tokens_separated_by_a_comment_do_not_touch() {
    let mut lexer = TestLexer::new(b"a/**/b");
    let a = lexer.next();
    let b = lexer.next();
    assert!(!b.touches(&a));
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
fn double_colon_is_one_symbol() {
    assert_eq!(
        lex("Data::create"),
        vec![id("Data"), T::Symbol("::"), id("create")]
    );
    assert_eq!(lex("a: b"), vec![id("a"), T::Symbol(":"), id("b")]);
    assert_eq!(lex("a :: b"), vec![id("a"), T::Symbol("::"), id("b")]);
}

#[test]
fn item_words_are_keywords() {
    for word in ["struct", "union", "enum", "trait"] {
        assert_eq!(lex(word), vec![T::Keyword(word)], "{word}");
    }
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
fn a_non_ascii_identifier_is_a_fault() {
    assert!(matches!(
        lex_err("é.0"),
        TokenFaultKind::NonAsciiIdentifier('é')
    ));
}

#[test]
fn a_tuple_field_must_stay_on_the_line_of_its_operand() {
    // `.` is always a symbol; the parser decides what a leading `.` on a new line means
    assert_eq!(lex("b\n.0"), vec![id("b"), T::Symbol("."), T::Uint(0)]);
}

#[test]
fn new_keywords_primitives_and_symbols_are_recognized() {
    assert_eq!(
        lex("is type new"),
        vec![T::Keyword("is"), T::Keyword("type"), id("new")]
    );
    assert_eq!(lex("a -> b"), vec![id("a"), T::Symbol("->"), id("b")]);
    assert_eq!(lex("x @ y"), vec![id("x"), T::Symbol("@"), id("y")]);
    assert_eq!(lex("a - > b").len(), 4);
    assert_eq!(lex("=>"), vec![T::Symbol("=>")]);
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

#[test]
fn block_comments_nest() {
    assert_eq!(lex("a /* x /* y */ z */ b"), vec![id("a"), id("b")]);
}

fn parse_error(src: &str) -> ParseError {
    match lex_err(src) {
        TokenFaultKind::ParseNumber(err) => err,
        other => panic!("{src}: {other}"),
    }
}

fn first_literal(src: &str) -> crate::token::Literal {
    use crate::token::TokenKind;
    let mut lexer = TestLexer::new(src.as_bytes());
    match lexer.next().kind {
        TokenKind::Literal(literal) => literal,
        other => panic!("{src}: {other:?}"),
    }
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
fn doc_comments_are_tokens_and_four_slashes_are_not() {
    use crate::token::TokenKind;
    let docs = |src: &str| {
        let mut lexer = TestLexer::new(src.as_bytes());
        let mut found = Vec::new();
        loop {
            let token = lexer.next();
            match token.kind {
                TokenKind::EndFile => return found,
                TokenKind::DocComment(doc) => found.push((doc.kind, doc.text.to_string())),
                _ => (),
            }
        }
    };

    assert_eq!(
        docs("/// hello\nx"),
        vec![(DocKind::Node, " hello".to_string())]
    );
    assert_eq!(
        docs("//! module"),
        vec![(DocKind::Inner, " module".to_string())]
    );
    assert!(docs("//// not a doc\n// plain\n/** block */").is_empty());
    assert_eq!(
        lex("/// doc\nx"),
        vec![T::Doc(DocKind::Node, " doc".to_string()), id("x")]
    );
}

/// Lexes `src` completely and returns every fault with its mode.
fn all_faults(src: &[u8]) -> Vec<(TokenFaultKind, utils::fault::FaultMode)> {
    let mut lexer = TestLexer::new(src);
    for _ in 0..1000 {
        if matches!(lexer.next().kind, crate::token::TokenKind::EndFile) {
            break;
        }
    }

    lexer
        .faults
        .into_iter()
        .map(|fault| (fault.kind, fault.mode))
        .collect()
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

/// Lexes `source` on its own thread: a lexer that never advances would hang the test run, not fail it.
fn finishes(source: &'static [u8]) -> bool {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = all_faults(source);
        let _ = sender.send(());
    });
    receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .is_ok()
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
fn a_lone_carriage_return_is_a_fault_but_crlf_is_not() {
    assert!(all_faults(b"a\r\nb").is_empty());
    let faults = all_faults(b"a\rb");
    assert!(matches!(
        faults.as_slice(),
        [(TokenFaultKind::BareCarriageReturn, _)]
    ));
}

#[test]
fn a_nul_character_is_a_fault() {
    let faults = all_faults(b"a \0 b");
    assert!(
        faults
            .iter()
            .any(|(kind, _)| matches!(kind, TokenFaultKind::NulInSource))
    );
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

#[test]
fn a_fault_is_not_reported_twice_after_an_unterminated_string_rewinds() {
    let faults = all_faults(b"\"oops\n\0\nnext");
    let nul = faults
        .iter()
        .filter(|(kind, _)| matches!(kind, TokenFaultKind::NulInSource))
        .count();
    assert_eq!(nul, 1);
}
