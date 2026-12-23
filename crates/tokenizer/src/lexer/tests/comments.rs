use super::*;

#[test]
fn symbols_are_separated_by_whitespace() {
    assert_eq!(lex("a = b"), vec![id("a"), T::Symbol("="), id("b")]);
}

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
fn block_comments_nest() {
    assert_eq!(lex("a /* x /* y */ z */ b"), vec![id("a"), id("b")]);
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
