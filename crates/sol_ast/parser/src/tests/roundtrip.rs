//! parse -> print -> parse -> print: the printed code must parse again, without a fault, into the tree it came
//! from (review A1). Comparing the two printouts is enough, as the printer shows what the tree holds.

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
