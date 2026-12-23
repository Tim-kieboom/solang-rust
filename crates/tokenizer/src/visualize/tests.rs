use utils::{
    collections::{shared_str::SharedStrFactory, vec_map::VecMapIndex},
    span::FileId,
    visualize::COMMENT_COLUMN,
};

use crate::{
    lexer::Lexer,
    token::{Token, TokenKind},
    visualize::tokens_to_code,
};

fn lex(source: &str) -> Vec<Token> {
    let mut factory = SharedStrFactory::new();
    let mut faults: Vec<crate::error::TokenFault> = vec![];
    let mut lexer = Lexer::new(source.as_bytes(), FileId::new_index(1));

    let mut tokens = vec![];
    loop {
        let token = lexer.next(&mut factory, &mut faults);
        if matches!(token.kind, TokenKind::EndFile) {
            return tokens;
        }
        tokens.push(token);
    }
}

fn visualized(source: &str) -> String {
    tokens_to_code(&lex(source))
}

/// The code of each line, without its comment.
fn code(text: &str) -> Vec<&str> {
    text.lines()
        .map(|line| line.split("  //").next().unwrap_or("").trim_end())
        .collect()
}

/// The comment of each line, without the slashes.
fn comments(text: &str) -> Vec<&str> {
    text.lines()
        .map(|line| line.split_once("// ").map_or("", |(_, comment)| comment))
        .collect()
}

#[test]
fn every_token_is_a_line_with_its_text_as_written() {
    let text = visualized("main() => 1");

    assert_eq!(code(&text), ["main", "(", ")", "=>", "1"]);
}

#[test]
fn the_comment_has_the_span_and_the_class_of_the_token() {
    let text = visualized("main()");

    assert_eq!(
        comments(&text),
        ["1:0 - 4 identifier", "1:4 - 5 symbol", "1:5 - 6 symbol"]
    );
}

#[test]
fn each_class_has_its_own_name() {
    let text = visualized("if x { 'a \"s\" 2 u8 /// doc");

    let classes: Vec<&str> = comments(&text)
        .iter()
        .map(|comment| comment.split(' ').next_back().unwrap_or(""))
        .collect();
    assert_eq!(
        classes,
        [
            "keyword",
            "identifier",
            "symbol",
            "lifetime",
            "literal",
            "literal",
            "type",
            "doc-comment"
        ]
    );
}

#[test]
fn a_token_after_a_line_break_is_marked() {
    let text = visualized("a\nb c");

    let comments = comments(&text);
    assert!(!comments[0].ends_with("(new line)"), "{comments:?}");
    assert!(comments[1].ends_with("(new line)"), "{comments:?}");
    assert!(!comments[2].ends_with("(new line)"), "{comments:?}");
}

#[test]
fn comments_start_at_the_shared_column() {
    let text = visualized("a bb ccc");

    for line in text.lines() {
        assert_eq!(line.find("//"), Some(COMMENT_COLUMN), "{line:?}");
    }
}

#[test]
fn a_string_is_written_quoted() {
    let text = visualized("\"hi there\"");

    assert_eq!(code(&text), ["\"hi there\""]);
}

#[test]
fn nothing_gives_nothing() {
    assert_eq!(visualized(""), "");
}

#[test]
fn the_text_ends_with_a_line_break() {
    assert!(visualized("a").ends_with('\n'));
}

#[test]
fn the_same_tokens_give_the_same_text() {
    assert_eq!(visualized("a b\nc"), visualized("a b\nc"));
}
