use crate::{FaultCursor, support::classify::*};
use ast::Fault;
use tokenizer::Cursor;
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

fn with<R>(src: &str, f: impl FnOnce(&mut FaultCursor) -> R) -> R {
    let mut factory = SharedStrFactory::new();
    let mut faults: Vec<Fault> = vec![];
    let mut cursor = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
    f(&mut cursor)
}

fn start(src: &str) -> StatementStart {
    with(src, |c| {
        let pos = c.position();
        let result = statement_start(c);
        assert_eq!(c.position(), pos, "classification must not consume: {src}");
        result
    })
}

/// Consumes the leading identifier, then asks about the generic `<` (the parser's situation).
fn generics(src: &str) -> bool {
    with(src, |c| {
        c.bump();
        let pos = c.position();
        let result = generic_args_follow(c);
        assert_eq!(c.position(), pos);
        result
    })
}

use StatementStart::*;
use tokenizer::token::keyword::Keyword;

#[test]
fn keywords_decide() {
    assert_eq!(start("if x { }"), Keyword(Keyword::If));
    assert_eq!(start("for x in y { }"), Keyword(Keyword::For));
    assert_eq!(start("match x { }"), Keyword(Keyword::Match));
    assert_eq!(start("return 1"), Keyword(Keyword::Return));
    assert_eq!(start("break"), Keyword(Keyword::Break));
    assert_eq!(start("continue"), Keyword(Keyword::Continue));
    assert_eq!(start("import crate.a"), Keyword(Keyword::Import));
    assert_eq!(start("struct Data(a int)"), Keyword(Keyword::Struct));
    assert_eq!(start("union U(A)"), Keyword(Keyword::Union));
    assert_eq!(start("enum E(A)"), Keyword(Keyword::Enum));
    assert_eq!(start("trait T { }"), Keyword(Keyword::Trait));
    assert_eq!(start("pub struct Data(a int)"), Keyword(Keyword::Struct));
}

#[test]
fn declares() {
    for src in [
        "a := 1",
        "_ := f()",
        "mut a := 1",
        "const a := 1",
        "a int := 1",
        "mut a char := 'f'",
        "const a u8 := 1",
        "p &mut int := &mut x",
        "p &int := &x",
        "p *int := x",
        "a [_]int := [1, 2]",
        "a [3]int := x",
        "a []int := x",
        "d [dyn]int := x",
        "s [&]int := x",
        "m List<int> := x",
        "m Map<str, List<int>> := x",
        "var (int, int) := (1, 2)",
        "n (id int, name str) := x",
        "(a, b) := x",
        "(a, mut b) := x",
        "pub const MAX u8 := 10",
        "pub(crate) const MAX := 10",
        "pub(this) const MAX := 10",
    ] {
        assert_eq!(start(src), Declare, "{src}");
    }
}

#[test]
fn functions() {
    for src in [
        "add(a int, b int) int { a + b }",
        "add(a int, b int) int => a + b",
        "const add(a int, b int) int => a + b",
        "mut add(a int) int => a",
        "pub(crate) const add(a int) int => a",
        "pub(this) add() {}",
        "pub(this) const add(a int) int => a",
        "add() {}",
        "add() => 1",
        "greet(name str, loud bool = false) { }",
        "add<T>(a T) T where T: Display => a",
        "add<T: Display + Clone>(a T) T => a",
        "add<T, U>(a T, b U) {}",
        "f(x) &int { }",
        "f(x) [3]int { }",
        "f(x) (int, int) { }",
        "f(x) List<int> { }",
        "f(x &str) Res<?&str, Fault> { }",
        "f(x &str) Res<[dyn]Spanned&, Fault> { }",
        "f(x &str) Res<[dyn]Stmt&, ParseFault&> { }",
        "f() Res<dyn Display, impl Debug> { }",
        "f(x) where T: Trait { }",
        "add(a int) int",
        "#[inline] add() {}",
        "#[inline]\npub add() {}",
    ] {
        assert_eq!(start(src), Function, "{src}");
    }
}

#[test]
fn calls_are_expressions() {
    for src in [
        "add(1, 2)",
        "add(1, 2).x",
        "add(1, 2) + 1",
        "add(1, 2)\nnext",
        "add(1, 2);",
        "add(1,\n 2)",
        "parse<int>(\"1\")",
        "pair<int, str>(1, \"a\")",
        "List<int>.new()",
        "Point<int>{x: 1}",
        "add(a)\n{ x }",
        "add(a)\nint",
    ] {
        assert_eq!(start(src), Expression, "{src}");
    }
}

#[test]
fn comparisons_and_assigns_are_expressions() {
    for src in [
        "a < b",
        "a < b && c > d",
        "a<b",
        "a <int>(1)",
        "a = 1",
        "a += 1",
        "a.b = 1",
        "a[0] = 1",
        "a [0] = 1",
        "*p = 3",
        "a & b",
        "a * b",
        "1 + 2",
        "-1",
        "x",
        "this.x",
        "int.('a')",
        "(1, 2)",
        "(a + b) * c",
        "(a, b)",
        "{ x }",
    ] {
        assert_eq!(start(src), Expression, "{src}");
    }
}

#[test]
fn methods_casts_and_method_blocks() {
    assert_eq!(start("u8::max() u8 => 255"), Method);
    assert_eq!(start("Data::value(&this) int => this.value"), Method);
    assert_eq!(start("Data::set(&mut this, v int) { }"), Method);
    assert_eq!(start("pub Data::value(&this) int => 1"), Method);
    assert_eq!(start("const Data::f() => 1"), Method);
    assert_eq!(start("List<int>::len(&this) int => 1"), Method);
    assert_eq!(start("&Data::f() {}"), Method);
    assert_eq!(start("Data::{ value(&this) int => 1 }"), MethodBlock);
    assert_eq!(start("Data::{\n a() {}\n}"), MethodBlock);
    assert_eq!(start("Data::This.(name str) => This{name, ..}"), Cast);
    assert_eq!(start("pub Data::This.(x int) => 1"), Cast);
}

#[test]
fn prefix_without_a_following_statement_is_not_misread() {
    assert_eq!(start("pub"), Expression);
    assert_eq!(start("mut"), Expression);
    assert_eq!(start("#"), Expression);
    assert_eq!(start("#[a"), Expression);
    assert_eq!(start(""), Expression);
}

#[test]
fn unbalanced_input_is_an_expression_not_a_hang() {
    for src in ["add(a, b", "add<T", "(a, b", "x [", "x &", "a <"] {
        assert_eq!(start(src), Expression, "{src}");
    }
}

#[test]
fn generics_in_expressions_follow_the_tight_rule() {
    // ok: tight `<`, balanced `>`, tight `(` `{` `.`
    for src in [
        "f<int>(1)",
        "pair<int, str>(1, \"a\")",
        "List<int>.new()",
        "Point<int>{x: 1}",
        "Map<str, List<int>>.new()",
        "f< int >(1)",
        "f<&int>(1)",
        "f<[3]int>(1)",
        "f<(int, str)>(1)",
        "f<_>(1)",
        "f<&mut int>(1)",
        "f<List<int>>(1)",
    ] {
        assert!(generics(src), "{src}");
    }
}

#[test]
fn comparisons_are_not_generics() {
    for src in [
        "f <int>(1)", // `<` does not touch `f`
        "f<int> (1)", // `>` does not touch `(`
        "f<int>",     // nothing after
        "f<int>x",    // not `(` `{` `.`
        "a < b",
        "a < b && c > d",
        "a<b && c>(d)", // `&&` is not type-like
        "a<b",          // never closed
        "a<b>",         //
        "a<1 + 2>(c)",  // `+` is not type-like
        "a<b>>(c)",     // `>>` closes more than are open
        "a < b > (c)",
    ] {
        assert!(!generics(src), "{src}");
    }
}

#[test]
fn the_documented_unspaced_ambiguity_reads_as_a_generic_call() {
    // GRAMMAR 5.2: `f(a<b, c>(d))` - the inner `a<b, c>(d)` is a generic call
    with("f(a<b, c>(d))", |c| {
        c.bump(); // f
        c.bump(); // (
        c.bump(); // a
        assert!(generic_args_follow(c));
    });
    // with spaces it is two comparisons
    with("f(a < b, c > (d))", |c| {
        c.bump();
        c.bump();
        c.bump();
        assert!(!generic_args_follow(c));
    });
}

#[test]
fn the_generics_scan_has_no_length_limit_and_ends_at_the_end_of_the_file() {
    let long = format!("a<{}>(x)", vec!["b"; 200].join(","));
    assert!(generics(&long));

    let never_closed = format!("a<{}", vec!["b"; 200].join(","));
    assert!(!generics(&never_closed));
}

#[test]
fn generics_without_a_current_less_is_false() {
    with("a + b", |c| {
        c.bump();
        assert!(!generic_args_follow(c));
    });
    with("<int>(1)", |c| assert!(!generic_args_follow(c)));
}

#[test]
fn classification_never_moves_the_cursor_on_any_prefix() {
    let src = "pub(crate) const add<T: Display>(a T, b Map<str, [3]int>) &int where T: X => a";
    let tokens = with(src, |c| {
        let mut n = 0;
        while !c.at_endfile() {
            c.bump();
            n += 1;
        }
        n
    });
    // every prefix of the token stream (cut by bytes at char boundaries) must classify without panic
    for end in 0..=src.len() {
        let prefix = &src[..end];
        let _ = start(prefix);
    }
    assert!(tokens > 10);
}

#[test]
fn an_import_is_a_keyword_start_after_any_visibility() {
    for src in [
        "import crate.a",
        "pub import crate.a",
        "pub(crate) import crate.a",
        "pub(this) import crate.a",
        "#[if(test)]\nimport crate.a",
        "#[if(test)]\npub(this) import crate.a",
    ] {
        assert_eq!(
            start(src),
            StatementStart::Keyword(Keyword::Import),
            "{src}"
        );
    }
}

#[test]
fn a_try_call_followed_by_a_line_is_not_a_function() {
    // the `?` ends the line: it is the try operator, not the start of the type `?method`
    assert_eq!(start("field(&mut fields, n)?\nmethod := 1"), Expression);
    assert_eq!(start("field(a)?   // note\nm := 1"), Expression);
    assert_eq!(start("f(a) ?int { }"), Function);
}

#[test]
fn an_associated_type_binding_in_a_bound_is_a_function() {
    assert_eq!(
        start("field<I: Iterator<Item = &'a str>>(f &mut I) => 1"),
        Function
    );
    assert_eq!(start("f(it impl Iterator<Item = int>) int { }"), Function);
}

#[test]
fn a_type_after_the_parens_needs_a_body_to_be_a_function() {
    // review P3: `* y` and `& y` start a type, but no body follows, so this is a call in an expression
    assert_eq!(start("f(x) * y"), Expression);
    assert_eq!(start("f(x) & y"), Expression);
    assert_eq!(start("f(x) &mut y"), Expression);
    assert_eq!(start("f(x) **y"), Expression);
    assert_eq!(start("f(x) int"), Function);

    assert_eq!(start("f(x) int { }"), Function);
    assert_eq!(start("f(x) *int => 1"), Function);
    assert_eq!(start("f(x) int where T: Eq { }"), Function);
    assert_eq!(start("f(x) int requires x > 0 { }"), Function);
    assert_eq!(start("f(x) int ensures result > 0 => 1"), Function);
}

/// Whether `skip_type` stops exactly before the `=>` that follows the type.
fn skips_whole_type(ty: &str) -> bool {
    let src = format!("{ty} =>");
    with(&src, |c| {
        let Some(end) = skip_type(c, 0) else {
            return false;
        };
        matches!(
            c.nth(end).kind,
            tokenizer::token::TokenKind::Symbol(tokenizer::token::symbol::Symbol::Arrow)
        )
    })
}

#[test]
fn skip_type_covers_every_type_the_parser_starts() {
    // review P4: `skip_type` drifted from `starts_type`
    for ty in [
        "int",
        "str",
        "Point",
        "Ast.File",
        "This.Output",
        "List<int>",
        "Map< str, List<int> >",
        "?int",
        "??int",
        "&int",
        "&mut int",
        "&'a int",
        "&&int",
        "&&mut int",
        "*int",
        "**int",
        "(int, int)",
        "[3]int",
        "[dyn]int",
        "[&]int",
        "dyn Display",
        "impl Iterator<Item = int>",
        "impl A + B",
        "Point&",
        "Fn(int)",
        "Fn(int) int",
        "Fn(int, str) ?int",
        "FnMut(int) int",
        "FnOnce() int",
        "Fn(Fn(int) int) int",
        "async Fn(int) int",
        "weak Node",
        "?&&int",
    ] {
        assert!(skips_whole_type(ty), "skip_type must skip `{ty}`");
    }
}

/// `starts_type` and `skip_type` are two copies of "what is a type" (review AR2): they must agree on the first
/// token of every type, and on tokens that are no type.
#[test]
fn starts_type_agrees_with_skip_type() {
    // `async Fn(..)` starts with a keyword `starts_type` does not know: known gap, see TODO.md
    for ty in [
        "int",
        "Point",
        "?int",
        "&int",
        "&&int",
        "*int",
        "**int",
        "(int, int)",
        "[3]int",
        "dyn A",
        "impl A",
        "Fn(int) int",
        "weak Node",
    ] {
        let starts = with(ty, |c| crate::starts_type(c.kind()));
        assert!(starts, "starts_type must accept `{ty}`");
        assert!(
            with(ty, |c| skip_type(c, 0).is_some()),
            "skip_type on `{ty}`"
        );
    }

    for not_a_type in ["1", "}", "=>", "return", "if", "+", "\"s\"", ",", ")"] {
        let starts = with(not_a_type, |c| crate::starts_type(c.kind()));
        let skips = with(not_a_type, |c| skip_type(c, 0).is_some());
        assert!(!starts && !skips, "`{not_a_type}` is no type");
    }
}

#[test]
fn a_declare_with_a_double_prefix_type_is_a_declare() {
    assert_eq!(start("x &&int := y"), Declare);
    assert_eq!(start("p **int := q"), Declare);
    assert_eq!(start("cb Fn(int) int := f"), Declare);
}

#[test]
fn a_function_returning_a_double_prefix_type_is_a_function() {
    assert_eq!(start("f() **int { q }"), Function);
    assert_eq!(start("f() &&int { q }"), Function);
    assert_eq!(start("f() Fn(int) int { q }"), Function);
}

#[test]
fn destructures_use_parentheses_and_a_leading_brace_is_a_block() {
    // review P5, O117
    assert_eq!(start("Run(result:, ..) := run()"), Declare);
    assert_eq!(start("Wrapper<int>(inner:) := w"), Declare);
    assert_eq!(start("(id:, name: n) := p"), Declare);
    assert_eq!(start("{a, b} := t"), Expression);
    assert_eq!(start("Run{result} := t"), Expression);
}
