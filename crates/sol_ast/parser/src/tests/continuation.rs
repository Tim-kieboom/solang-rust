//! Line continuation (GRAMMAR 1.2, O23): a line that starts with a binary-only operator continues the
//! previous line. Operators with a prefix form (`-` `+` `*` `&` `!` `..`) never do.

use super::file::ok;

#[test]
fn a_line_starting_with_logical_and_continues_the_previous_line() {
    assert_eq!(
        ok("f() {\n ready := a\n && b\n}"),
        "f() none {\n    ready := a && b\n}"
    );
}

#[test]
fn a_line_starting_with_logical_or_continues_the_previous_line() {
    assert_eq!(
        ok("f() {\n ready := a\n || b\n}"),
        "f() none {\n    ready := a || b\n}"
    );
}

#[test]
fn several_continuation_lines_chain() {
    assert_eq!(
        ok("f() {\n ready := a > 0\n && b > 0\n || c\n}"),
        "f() none {\n    ready := ((a > 0) && (b > 0)) || c\n}"
    );
}

#[test]
fn every_binary_only_operator_may_start_a_continuation_line() {
    for operator in [
        "&&", "||", "==", "!=", ">", "<=", ">=", "/", "%", "|", "^", "<<", ">>", "**", "</",
    ] {
        let source = format!("f() {{\n x := a\n {operator} b\n}}");
        let expected = format!("f() none {{\n    x := a {operator} b\n}}");
        assert_eq!(ok(&source), expected, "{operator}");
    }
}

#[test]
fn a_continuation_line_does_not_end_the_statement_early() {
    // `other` is a statement of its own, the continuation belongs to `ready`
    assert_eq!(
        ok("f() {\n ready := a\n && b\n other := c\n}"),
        "f() none {\n    ready := a && b\n    other := c\n}"
    );
}

#[test]
fn operators_with_a_prefix_form_start_a_new_statement() {
    for (operator, printed) in [("-", "-b"), ("*", "*b"), ("&", "&b"), ("!", "!b")] {
        let source = format!("f() {{\n x := a\n {operator}b\n}}");
        let expected = format!("f() none {{\n    x := a\n    {printed}\n}}");
        assert_eq!(ok(&source), expected, "{operator}");
    }
}

/// Only a cast to a type in angle brackets and a head with generics in front begin with `<`.
#[test]
fn a_line_starting_with_less_than_starts_anew() {
    let code = ok("a() int => 1\n<T> [..]T::{ b(&this) {} }");
    assert!(code.contains("b<T>"), "{code}");
    let code = ok("a() int => x\n<T: Debug> T::impl Debug {}");
    assert!(code.contains("impl"), "{code}");
    let code = ok("f() {\n x := a\n <&str>.(b)\n}");
    assert!(code.contains("x := a\n"), "{code}");
}

#[test]
fn a_trailing_operator_continues_onto_the_next_line() {
    assert_eq!(
        ok("f() {\n total := a +\n b *\n c\n}"),
        "f() none {\n    total := a + (b * c)\n}"
    );
}

#[test]
fn a_leading_double_reference_with_nothing_to_continue_is_still_a_reference() {
    // `&&x` is a reference to a reference (5.2): at the start of a block there is no line to continue
    assert_eq!(ok("f() {\n &&b\n}"), "f() none {\n    &&b\n}");
}

#[test]
fn an_expression_is_called_by_the_parentheses_after_it_on_its_line() {
    // GRAMMAR 5: `postfix = primary ( call | .. )*`, so a field in parentheses is called and not read as a method.
    // At the start of a statement `g(1)(2)` is a definition (statement rule 5), so it is bound here
    assert_eq!(
        ok("f() {\n (a.run)()\n x := g(1)(2)\n}"),
        "f() none {\n    (a.run)()\n    x := (g(1))(2)\n}"
    );
}

#[test]
fn parentheses_on_the_next_line_call_nothing() {
    assert_eq!(
        ok("f() {\n x := a\n (b)\n}"),
        "f() none {\n    x := a\n    b\n}"
    );
}
