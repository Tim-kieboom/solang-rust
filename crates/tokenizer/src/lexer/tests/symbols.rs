use super::*;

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
fn declare_and_assign_are_distinct() {
    assert_eq!(lex("x := 1"), vec![id("x"), T::Symbol(":="), T::Uint(1)]);
    assert_eq!(lex("x = 1"), vec![id("x"), T::Symbol("="), T::Uint(1)]);
}

#[test]
fn identifier_is_lexed() {
    assert_eq!(lex("foo"), vec![id("foo")]);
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
fn a_non_ascii_identifier_is_a_fault() {
    assert!(matches!(
        lex_err("é.0"),
        TokenFaultKind::NonAsciiIdentifier('é')
    ));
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
