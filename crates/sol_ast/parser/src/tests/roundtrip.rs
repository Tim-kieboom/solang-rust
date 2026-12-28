//! parse -> print -> parse -> print: the printed code must parse again, without a fault, into the tree it came
//! from (review A1). Comparing the two printouts is enough, as the printer shows what the tree holds.

use ast::{Assoc, BinaryOperatorKind};

use super::file::parse;

fn round_trip(source: &str) -> String {
    let first = parse(source);
    assert!(first.faults.is_empty(), "{source}: {:?}", first.faults);

    let second = parse(&first.code);
    assert!(
        second.faults.is_empty(),
        "{source} printed as {:?}: {:?}",
        first.code,
        second.faults
    );
    assert_eq!(first.code, second.code, "{source}");
    first.code
}

#[test]
fn an_operator_under_a_ref_or_a_deref_keeps_its_parentheses() {
    for (source, wanted) in [
        ("f() => &(a + b)", "&(a + b)"),
        ("f() => *(a + b)", "*(a + b)"),
        ("f() => &mut (a + b)", "&mut (a + b)"),
        ("f() => &(*p)", "&*p"),
    ] {
        let code = round_trip(source);
        assert!(code.contains(wanted), "{source}: printed {code:?}");
    }
}

#[test]
fn a_prefix_operator_under_a_postfix_one_keeps_its_parentheses() {
    for (source, wanted) in [
        ("f() => (&x).len()", "(&x).len()"),
        ("f() => (*p).x", "(*p).x"),
        ("f() => (a..b).len()", "(a..b).len()"),
        ("f() => (a + b).x", "(a + b).x"),
        ("f() => (*p)[0]", "(*p)[0]"),
        ("f() => (&x)?", "(&x)?"),
    ] {
        let code = round_trip(source);
        assert!(code.contains(wanted), "{source}: printed {code:?}");
    }
}

#[test]
fn a_range_keeps_its_parentheses_as_an_operand() {
    for source in [
        "f() => (a..b) + 1",
        "f() => 1 + (a..b)",
        "f() => (a..b)..c",
        "f() => &(a..b)",
    ] {
        round_trip(source);
    }
}

#[test]
fn expressions_that_need_no_parentheses_print_without() {
    for (source, wanted) in [
        ("f() => &x.len()", "&x.len()"),
        ("f() => *p.x", "*p.x"),
        ("f() => &a", "&a"),
        ("f() => a.b.c(1)[2]", "a.b.c(1)[2]"),
    ] {
        let code = round_trip(source);
        assert!(code.contains(wanted), "{source}: printed {code:?}");
    }
}

/// How the printer groups `a OP1 b OP2 c`, found by parsing it and reading the parentheses back.
fn grouping(first: BinaryOperatorKind, second: BinaryOperatorKind) -> Option<String> {
    let source = format!("f() => a {first} b {second} c");
    let parsed = parse(&source);
    if !parsed.faults.is_empty() {
        return None;
    }

    // the printer parenthesises every nested operator, and the printout parses again to itself
    assert_eq!(round_trip(&source), parsed.code, "{source}");
    Some(parsed.code)
}

#[test]
fn the_parser_groups_every_pair_of_binary_operators_as_the_ast_table_says() {
    // the table of the AST (precedence, associativity) is the one the parser reads (review AR2)
    let mut chained = 0;
    for &first in BinaryOperatorKind::VARIANTS {
        for &second in BinaryOperatorKind::VARIANTS {
            let Some(code) = grouping(first, second) else {
                // only an operator that cannot chain with the other may fail to parse
                assert!(
                    first.assoc() == Assoc::None && first.precedence() == second.precedence()
                        || second.is_range()
                        || first.is_range()
                        || first.is_relational() && second.is_relational(),
                    "`a {first} b {second} c` does not parse"
                );
                continue;
            };
            chained += 1;

            let left_first = match first.precedence().cmp(&second.precedence()) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                std::cmp::Ordering::Equal => first.assoc() != Assoc::Right,
            };
            let wanted = if left_first {
                format!("(a {first} b) {second} c")
            } else {
                format!("a {first} (b {second} c)")
            };
            // ranges print without spaces: only the parentheses and the operators matter here
            let squeeze = |text: &str| text.split_whitespace().collect::<String>();
            assert!(
                squeeze(&code).contains(&squeeze(&wanted)),
                "`a {first} b {second} c` printed {code:?}, wanted {wanted:?}"
            );
        }
    }
    assert!(chained > 500, "only {chained} pairs parsed");
}

#[test]
fn an_associated_constant_is_read_in_a_trait_and_an_impl() {
    // GRAMMAR 2.3: `assoc_const = 'const' IDENT type [ '=>' expr ]`
    for (source, wanted) in [
        ("trait A { const MAX This }", "const MAX This"),
        ("trait A { const SIDES u8 => 4 }", "const SIDES u8 => 4"),
        ("u8::impl A { const MAX u8 => 255 }", "const MAX u8 => 255"),
    ] {
        let code = round_trip(source);
        assert!(code.contains(wanted), "{source}: printed {code:?}");
    }
}

#[test]
fn an_unsafe_block_and_an_unsafe_function_keep_their_word() {
    // GRAMMAR 2.2 and 5.12
    for (source, wanted) in [
        ("f() => unsafe { g() }", "unsafe {"),
        ("f() {\n    unsafe { g() }\n}", "unsafe {"),
        ("f() {\n    x := 1 + unsafe { g() }\n}", "1 + unsafe {"),
        ("unsafe f() => 1", "unsafe f()"),
        ("pub unsafe f() => 1", "pub unsafe f()"),
        ("unsafe u8::f(this) => 1", "unsafe "),
        ("u8::{\n    pub unsafe f(this) => 1\n}", "unsafe "),
        ("trait A { unsafe f(&this) }", "unsafe f("),
    ] {
        let code = round_trip(source);
        assert!(code.contains(wanted), "{source}: printed {code:?}");
    }
}

#[test]
fn a_where_of_an_impl_bounds_a_parameter_of_the_head() {
    // GRAMMAR 2.3: `impl_def = 'impl' [generics_def] [modifier] type [where_clause] ..`
    for (source, wanted) in [
        (
            "List<T>::impl Show where T: Show {}",
            "::impl Show where T: Show",
        ),
        (
            "List<T>::{ impl Show where T: Show + Eq {} }",
            "where T: Show + Eq",
        ),
    ] {
        let code = round_trip(source);
        assert!(code.contains(wanted), "{source}: printed {code:?}");
    }
}
