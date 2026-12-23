//! The syntax gol adds to sol (GOL.md): `shared struct` / `shared enum`, `weak` fields, weak captures
//! `Fn{weak w => ..}` and `sol { }`. It is read in `.gol` files only.

use super::file::{faults_of, parse_as};
use crate::FaultTag;
use ast::Language;

fn gol(source: &str) -> String {
    let parsed = parse_as(Language::Gol, source);
    assert!(parsed.faults.is_empty(), "{source:?}: {:?}", parsed.faults);
    let again = parse_as(Language::Gol, &parsed.code);
    assert!(
        again.faults.is_empty(),
        "{:?}: {:?}",
        parsed.code,
        again.faults
    );
    assert_eq!(again.code, parsed.code, "{source:?} does not round-trip");
    parsed.code
}

fn sol_kinds(source: &str) -> Vec<FaultTag> {
    parse_as(Language::Sol, source).faults
}

#[test]
fn a_shared_struct_and_enum() {
    assert!(
        gol("shared struct Account(email str, balance int)").starts_with("shared struct Account(")
    );
    assert!(
        gol("pub(crate) shared struct Site(name str)")
            .starts_with("pub(crate) shared struct Site(")
    );
    assert!(gol("shared enum Shape(Circle(int), Empty)").starts_with("shared enum Shape("));
}

#[test]
fn a_shared_struct_keeps_its_methods() {
    let code = gol("shared struct Feed(listeners [dyn]int = [])::{\n make() This => This(..)\n}");
    assert!(code.starts_with("shared struct Feed("), "{code}");
}

#[test]
fn a_weak_field() {
    let code = gol("shared struct Site(name str, account weak Account)");
    assert!(code.contains("account weak Account"), "{code}");
    let code = gol("shared struct Site(accounts [dyn]weak Account)");
    assert!(code.contains("[dyn]weak Account"), "{code}");
}

#[test]
fn weak_is_a_plain_name_elsewhere() {
    // a field or a parameter called `weak`, and a type called `weak`, still work
    gol("f(weak int) int => weak");
    gol("struct S(weak int)");
    gol("struct S(a weak)");
}

#[test]
fn weak_captures_come_before_the_parameters() {
    for (source, head) in [
        ("f() { g(Fn{weak w => w.redraw()}) }", "weak w =>"),
        (
            "f() { g(Fn{weak w, item => w.show(item)}) }",
            "weak w, item =>",
        ),
        (
            "f() { g(Fn{weak a, weak b, x => a.go(b, x)}) }",
            "weak a, weak b, x =>",
        ),
    ] {
        let code = gol(source);
        assert!(code.contains(head), "{source}: {code}");
    }
}

#[test]
fn a_sol_block_is_an_expression() {
    let code = gol("f(text str) uint {\n n := sol {\n mut n := 0\n n\n }\n n\n}");
    assert!(code.contains("n := sol {"), "{code}");
    let code = gol("f() { body := sol { out.build() } }");
    assert!(code.contains("sol {"), "{code}");
}

#[test]
fn sol_is_an_ordinary_name_in_a_sol_file() {
    assert!(faults_of("f() { sol := 1\n sol + 1 }").is_empty());
    assert!(sol_kinds("f() { sol := 1 }").is_empty());
}

#[test]
fn gol_syntax_in_a_sol_file_is_a_fault() {
    for source in [
        "shared struct S(a int)",
        "shared enum E(A, B)",
        "struct S(a weak T)",
        "f() { g(Fn{weak w => w}) }",
    ] {
        assert!(
            sol_kinds(source).contains(&FaultTag::GolOnly),
            "{source}: {:?}",
            sol_kinds(source)
        );
    }
}
