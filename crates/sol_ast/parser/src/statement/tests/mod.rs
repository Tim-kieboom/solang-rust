mod pattern;
use crate::Abort;
use crate::FaultTag;
use crate::statement::*;

use crate::HasCursor;
use crate::tests::{Run, run};

struct Outcome {
    shown: String,
    faults: Vec<FaultTag>,
    left: String,
}

/// Runs one statement.
fn parse_statement(source: &str) -> Outcome {
    let Run {
        result,
        faults,
        left,
    } = run(source, |parser| {
        statement(parser).map(|id| parser.show_statement(id))
    });
    Outcome {
        shown: result.unwrap_or_else(|Abort| "<abort>".to_string()),
        faults: faults.iter().map(|fault| fault.kind.tag()).collect(),
        left,
    }
}

/// Runs one block (`{ ... }`).
fn parse_block(source: &str) -> Outcome {
    let Run {
        result,
        faults,
        left,
    } = run(source, |parser| {
        block(parser).map(|id| parser.show_body(id))
    });
    Outcome {
        shown: result.unwrap_or_else(|_| "<abort>".to_string()),
        faults: faults.iter().map(|fault| fault.kind.tag()).collect(),
        left,
    }
}

/// A statement without faults and nothing left over.
fn ok_statement(source: &str) -> String {
    let outcome = parse_statement(source);
    assert!(outcome.faults.is_empty(), "{source}: {:?}", outcome.faults);
    assert_eq!(outcome.left, "", "{source}");
    outcome.shown
}

fn ok_block(source: &str) -> String {
    let outcome = parse_block(source);
    assert!(outcome.faults.is_empty(), "{source}: {:?}", outcome.faults);
    assert_eq!(outcome.left, "", "{source}");
    outcome.shown
}

/// A statement that aborts with exactly one fault of the kind `kind`.
fn fails_statement(source: &str, kind: FaultTag) {
    let outcome = parse_statement(source);
    assert_eq!(outcome.shown, "<abort>", "{source}");
    assert_eq!(outcome.faults.len(), 1, "{source}: {:?}", outcome.faults);
    assert!(outcome.faults[0] == kind, "{source}: {:?}", outcome.faults);
}

#[test]
fn declarations() {
    assert_eq!(ok_statement("a := 1"), "(declare a 1)");
    assert_eq!(ok_statement("mut a := 1"), "(declare mut a 1)");
    assert_eq!(ok_statement("const a := 1"), "(declare const a 1)");
    assert_eq!(ok_statement("a int := 1"), "(declare a:int 1)");
    assert_eq!(
        ok_statement("mut a char := 'f'"),
        "(declare mut a:char lit)"
    );
    assert_eq!(ok_statement("_ := f()"), "(declare _ (call f))");
    assert_eq!(ok_statement("(a, mut b) := x"), "(declare (a,mut b) x)");
    assert_eq!(ok_statement("a := b + 1"), "(declare a (+ b 1))");
    assert_eq!(ok_statement("m List<int> := x"), "(declare m:List<int> x)");
}

#[test]
fn declaration_errors() {
    fails_statement("a :=", FaultTag::ExpectedExactToken);
    fails_statement("a := 1 2", FaultTag::ExpectedStatementEnd);
    fails_statement("a int = 1", FaultTag::ExpectedStatementEnd);
}

#[test]
fn visibility_on_a_local_is_a_fault_but_the_statement_still_parses() {
    let outcome = parse_statement("pub a := 1");
    assert_eq!(outcome.shown, "(declare pub a 1)");
    assert_eq!(outcome.faults, [FaultTag::VisibilityNotAllowed]);
    assert!(outcome.faults[0] == FaultTag::VisibilityNotAllowed);
}

#[test]
fn globals_must_be_const() {
    let global = |source: &str| {
        run(source, |parser| {
            declare(parser, DeclareScope::Global).map(|id| parser.show_statement(id))
        })
    };

    let Run { result, faults, .. } = global("const MAX u8 := 10");
    assert_eq!(result.unwrap_or_default(), "(declare const MAX:u8 10)");
    assert!(faults.is_empty());

    let Run { result, faults, .. } = global("pub const MAX := 10");
    assert_eq!(result.unwrap_or_default(), "(declare pub const MAX 10)");
    assert!(faults.is_empty());

    let Run { result, faults, .. } = global("mut g := 1");
    assert!(result.is_err());
    assert!(faults[0].kind.tag() == FaultTag::GlobalMutable);

    let Run { result, faults, .. } = global("g := 1");
    assert!(result.is_err());
    assert!(faults[0].kind.tag() == FaultTag::GlobalNotConst);
}

#[test]
fn assignments() {
    assert_eq!(ok_statement("a = 1"), "(assign a 1)");
    assert_eq!(ok_statement("a.b = 1"), "(assign (. a b) 1)");
    assert_eq!(ok_statement("a[0] = 1"), "(assign (idx a 0) 1)");
    assert_eq!(ok_statement("*p = 3"), "(assign (deref p) 3)");
    assert_eq!(
        ok_statement("a.b[i].c = x + 1"),
        "(assign (. (idx (. a b) i) c) (+ x 1))"
    );
}

#[test]
fn compound_assignments_share_the_place() {
    assert_eq!(ok_statement("a += 1"), "(assign += a 1)");
    assert_eq!(ok_statement("a -= 1"), "(assign -= a 1)");
    assert_eq!(ok_statement("a *= b + 1"), "(assign *= a (+ b 1))");
    assert_eq!(ok_statement("a /= 2"), "(assign /= a 2)");
    assert_eq!(ok_statement("a %= 2"), "(assign %= a 2)");
    assert_eq!(ok_statement("a &= b"), "(assign &= a b)");
    assert_eq!(ok_statement("a |= b"), "(assign |= a b)");
    assert_eq!(ok_statement("a ^= b"), "(assign ^= a b)");
    assert_eq!(ok_statement("a.b += 1"), "(assign += (. a b) 1)");
}

#[test]
fn assignment_errors() {
    fails_statement("1 = 2", FaultTag::InvalidAssignTarget);
    fails_statement("f(x) = 1", FaultTag::InvalidAssignTarget);
    fails_statement("a + b = 1", FaultTag::InvalidAssignTarget);
    fails_statement("a.b := 1", FaultTag::DeclareTargetNotPattern);
    fails_statement("a =", FaultTag::ExpectedExactToken);
}

#[test]
fn return_statements() {
    assert_eq!(ok_statement("return"), "(return)");
    assert_eq!(ok_statement("return 1"), "(return 1)");
    assert_eq!(ok_statement("return a + 1"), "(return (+ a 1))");
    assert_eq!(ok_block("{ return; }"), "{(return)}");
    // the value must be on the same line
    let outcome = parse_statement("return\nx");
    assert_eq!(outcome.shown, "(return)");
    assert_eq!(outcome.left, "x");
    assert!(outcome.faults.is_empty());
}

#[test]
fn expression_statements() {
    assert_eq!(ok_statement("f(1)"), "(expr (call f 1))");
    assert_eq!(ok_statement("x"), "(expr x)");
    assert_eq!(ok_block("{ x; }"), "{(expr; x)}");
    assert_eq!(ok_statement("a.m(1)"), "(expr (call m a 1))");
    fails_statement("a b", FaultTag::ExpectedStatementEnd);
}

#[test]
fn break_and_continue() {
    assert_eq!(ok_statement("break"), "(expr Break)");
    assert_eq!(ok_statement("continue"), "(expr Continue)");
    assert_eq!(ok_block("{ break; }"), "{(expr; Break)}");
}

#[test]
fn a_statement_ends_at_a_newline_a_semicolon_or_a_closer() {
    let outcome = parse_statement("a\nb");
    assert_eq!(outcome.shown, "(expr a)");
    assert_eq!(outcome.left, "b");

    let outcome = parse_statement("a; b");
    assert_eq!(outcome.shown, "(expr; a)");
    assert_eq!(outcome.left, "b");

    let outcome = parse_statement("a }");
    assert_eq!(outcome.shown, "(expr a)");
    assert_eq!(outcome.left, "}");
}

#[test]
fn blocks() {
    assert_eq!(ok_block("{ }"), "{}");
    assert_eq!(ok_block("{}"), "{}");
    assert_eq!(
        ok_block("{ a := 1\n b := 2 }"),
        "{(declare a 1) (declare b 2)}"
    );
    assert_eq!(
        ok_block("{ a := 1; b := 2 }"),
        "{(declare a 1) (declare b 2)}"
    );
    assert_eq!(
        ok_block("{\n a := 1\n\n b = a\n}"),
        "{(declare a 1) (assign b a)}"
    );
    // the last expression without `;` is the tail, with `;` it is a statement
    assert_eq!(ok_block("{ a + b }"), "{(expr (+ a b))}");
    assert_eq!(ok_block("{ print(a); }"), "{(expr; (call print a))}");
    assert_eq!(ok_block("{ a := 1\n a }"), "{(declare a 1) (expr a)}");
    assert_eq!(ok_block("{ return a + b }"), "{(return (+ a b))}");
}

#[test]
fn a_semicolon_between_statements_on_one_line_is_valid() {
    assert_eq!(
        ok_block("{ a(); b() }"),
        "{(expr; (call a)) (expr (call b))}"
    );
    assert_eq!(
        ok_block("{ a := 1; b := 2 }"),
        "{(declare a 1) (declare b 2)}"
    );
}

#[test]
fn a_semicolon_after_the_last_expression_of_a_block_is_valid() {
    assert_eq!(ok_block("{ a() }"), "{(expr (call a))}");
    assert_eq!(ok_block("{\n a();\n}"), "{(expr; (call a))}");
}

#[test]
fn a_semicolon_at_the_end_of_a_line_is_a_fault() {
    let outcome = parse_block("{\n a();\n b()\n}");
    assert_eq!(
        outcome.faults,
        [FaultTag::MisplacedSemicolon],
        "{:?}",
        outcome.faults
    );
    assert!(outcome.faults[0] == FaultTag::MisplacedSemicolon);
    // the statements are kept
    assert_eq!(outcome.shown, "{(expr; (call a)) (expr (call b))}");

    let outcome = parse_block("{\n a := 1;\n}");
    assert_eq!(
        outcome.faults,
        [FaultTag::MisplacedSemicolon],
        "{:?}",
        outcome.faults
    );
}

#[test]
fn a_semicolon_that_is_not_followed_by_a_statement_is_a_fault() {
    let outcome = parse_statement("a();");
    assert_eq!(
        outcome.faults,
        [FaultTag::MisplacedSemicolon],
        "{:?}",
        outcome.faults
    );

    // a declaration is not a block tail, so its `;` before `}` is a fault too
    let outcome = parse_block("{ a := 1; }");
    assert_eq!(
        outcome.faults,
        [FaultTag::MisplacedSemicolon],
        "{:?}",
        outcome.faults
    );
}

#[test]
fn empty_statements_are_faults() {
    let outcome = parse_block("{ a := 1;; }");
    assert_eq!(outcome.faults, [FaultTag::EmptyStatement]);
    assert!(outcome.faults[0] == FaultTag::EmptyStatement);
    assert_eq!(outcome.shown, "{(declare a 1)}");

    let outcome = parse_block("{ ; }");
    assert_eq!(outcome.faults, [FaultTag::EmptyStatement]);
    assert_eq!(outcome.shown, "{}");
}

#[test]
fn a_fault_in_one_statement_does_not_hide_the_next() {
    let outcome = parse_block("{ a := 1 2\n b := 3 }");
    assert_eq!(
        outcome.faults,
        [FaultTag::ExpectedStatementEnd],
        "{:?}",
        outcome.faults
    );
    assert_eq!(outcome.shown, "{(declare b 3)}");
    assert_eq!(outcome.left, "");

    let outcome = parse_block("{ x := \n }\n");
    assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken]);
}

#[test]
fn a_fault_in_one_statement_does_not_change_how_later_ones_parse() {
    let outcome = parse_block("{ 1 = 2\n a := 1\n b = a }");
    assert_eq!(outcome.faults, [FaultTag::InvalidAssignTarget]);
    assert_eq!(outcome.shown, "{(declare a 1) (assign b a)}");
}

#[test]
fn several_faults_are_all_reported() {
    let outcome = parse_block("{ a := 1 2\n b := 3 4\n c := 5 }");
    assert_eq!(
        outcome.faults,
        [
            FaultTag::ExpectedStatementEnd,
            FaultTag::ExpectedStatementEnd
        ]
    );
    assert_eq!(outcome.shown, "{(declare c 5)}");
}

#[test]
fn an_unclosed_block_is_one_fault() {
    let outcome = parse_block("{ a := 1");
    assert_eq!(outcome.shown, "<abort>");
    assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken]);
}

#[test]
fn nested_functions_are_statements() {
    assert_eq!(
        ok_block("{ inner(x int) int => x * 2\n inner(21) }"),
        "{(fn mut inner(x:int) int {(expr (* x 2))}) (expr (call inner 21))}"
    );
}

#[test]
fn visibility_on_a_nested_function_is_a_fault_but_it_still_parses() {
    let outcome = parse_block("{ pub inner() {} }");
    assert_eq!(outcome.faults, [FaultTag::VisibilityNotAllowed]);
    assert!(outcome.faults[0] == FaultTag::VisibilityNotAllowed);
    assert_eq!(outcome.shown, "{(fn pub mut inner() none {})}");
}

#[test]
fn items_that_belong_at_the_top_level_are_faults_in_a_body() {
    for (source, tag) in [
        ("{ trait T {} }", FaultTag::TopLevelKeywordInBody),
        ("{ extern \"C\" { f() } }", FaultTag::TopLevelKeywordInBody),
    ] {
        let outcome = parse_block(source);
        assert_eq!(outcome.faults, [tag], "{source}");
        assert_eq!(outcome.shown, "{}", "{source}");
    }
}

#[test]
fn types_and_blocks_stand_in_a_body() {
    // GRAMMAR 4.5
    for source in [
        "{ struct S(a int) }",
        "{ enum E (A, B(int)) }",
        "{ type Ids := [dyn]int }",
        "{ type Id := distinct int }",
        "{ struct S(a int)::{ get(&this) int => 1 } }",
        "{ S::{ get(&this) int => 1 }\n struct S(a int) }",
        "{ struct S(a int)\n S::impl AutoClone {}\n x := 1 }",
        "{ import crate.a }",
        "{ import (\n crate.a\n crate.b.*\n )\n x := 1 }",
    ] {
        ok_block(source);
    }
}

#[test]
fn an_item_in_a_body_and_its_members_have_no_visibility() {
    // GRAMMAR 4.5: a fault, and the rest still parses
    for source in [
        "{ pub struct S(a int) }",
        "{ pub(crate) enum E (A) }",
        "{ pub type Id := int }",
        "{ pub import crate.a }",
        "{ struct S(pub a int) }",
        "{ struct S(a int)::{ pub get(&this) int => 1 } }",
    ] {
        let outcome = parse_block(source);
        assert_eq!(outcome.faults, [FaultTag::VisibilityNotAllowed], "{source}");
        assert_ne!(outcome.shown, "{}", "{source}");
    }
}

#[test]
fn the_short_form_of_a_method_in_a_body_is_the_rust_spelling_of_a_call() {
    // GRAMMAR 4.5 and 7.1
    let outcome = parse_block("{ Data::f() {} }");

    assert_eq!(outcome.faults, [FaultTag::RustSpelling]);
}

#[test]
fn finish_statement_distinguishes_the_ends() {
    let end = |source: &str| {
        run(source, |parser| {
            parser.cursor().bump();
            finish_statement(parser.cursor())
        })
    };

    assert_eq!(end("a;").result, Ok(true));
    assert_eq!(end("a\nb").result, Ok(false));
    assert_eq!(end("a }").result, Ok(false));
    assert_eq!(end("a").result, Ok(false));
    assert!(end("a b").result.is_err());
    let faults = end("a b").faults;
    assert_eq!(faults.len(), 1);
    assert!(faults[0].kind.tag() == FaultTag::ExpectedStatementEnd);
}

#[test]
fn statement_lists_always_end() {
    for source in [
        "} ) ] ( {",
        "a\nb\nc",
        ") ) )\n} }",
        "( ( (",
        ";;;;",
        "a ; ; b\n; c",
        "1 = 2 = 3",
        ":= := :=",
        "return return return",
        "pub pub pub",
        "a := := 1",
    ] {
        for scope in [Scope::File, Scope::Block] {
            let Run { left, .. } = run(source, |parser| {
                let _ = statement_list(parser, scope);
                // a block scope stops at `}`: the caller consumes it
                while parser.cursor().at_symbol(Symbol::CurlyClose) {
                    parser.cursor().bump();
                    let _ = statement_list(parser, scope);
                }
            });
            assert_eq!(left, "", "{source} {scope:?}");
        }
    }
}

#[test]
fn every_prefix_of_a_body_terminates() {
    let source =
        "{ pub a := 1\n inner(x int) int => x\n a.b[0] += f(1, c: 2)\n return a\n b := (c, d)\n }";
    for end in 0..=source.len() {
        let _ = run(&source[..end], |parser| block(parser).is_ok());
    }
}

#[test]
fn depth_is_restored_after_a_block() {
    let Run { result, .. } = run("{ a := 1\n inner() { b := 2 } }", |parser| {
        let ok = block(parser).is_ok();
        (ok, parser.depth().level())
    });
    assert_eq!(result, (true, 0));
}
