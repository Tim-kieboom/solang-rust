use crate::file::*;
use crate::{FaultKind, FaultTag};
use ast::{AstContext, CrateId, Language, visualize::file_to_code};

use tokenizer::error::{ParseTag, TokenFaultKind};
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

pub(super) struct Parsed {
    pub(super) code: String,
    pub(super) faults: Vec<FaultTag>,
    /// The tags of the number and string faults of the lexer (`Token` in `faults`).
    pub(super) literals: Vec<ParseTag>,
    pub(super) items: usize,
}

pub(super) fn parse(source: &str) -> Parsed {
    parse_as(Language::Sol, source)
}

pub(super) fn parse_as(language: Language, source: &str) -> Parsed {
    let mut context = AstContext::new();
    let crate_id = context.root();
    let mut factory = SharedStrFactory::new();
    let ParseOutcome { file, faults } = parse_file_as(
        language,
        source.as_bytes(),
        FileId::ERROR,
        crate_id,
        &mut context,
        &mut factory,
    )
    .unwrap_or_else(|fault| panic!("{source:?}: {fault:?}"));

    let krate = context.root_crate();
    Parsed {
        code: file_to_code(krate, &file),
        faults: faults.iter().map(|fault| fault.kind.tag()).collect(),
        literals: faults
            .iter()
            .filter_map(|fault| match &fault.kind {
                FaultKind::Token(TokenFaultKind::ParseNumber(error)) => Some(error.tag()),
                _ => None,
            })
            .collect(),
        items: file.items.len(),
    }
}

/// Asserts that the file has a fault of the tag `tag`.
pub(super) fn assert_fault(source: &str, tag: FaultTag) {
    let parsed = parse(source);
    assert!(
        parsed.faults.contains(&tag),
        "{source:?}: expected {tag}, got {:?}",
        parsed.faults
    );
}

/// Asserts that the lexer reported a literal fault of the tag `tag` (`BadSuffix`, ..).
pub(super) fn assert_literal_fault(source: &str, tag: ParseTag) {
    let parsed = parse(source);
    assert!(
        parsed.literals.contains(&tag),
        "{source:?}: expected {tag}, got {:?}",
        parsed.literals
    );
}

/// No faults; the printed code of the file.
pub(super) fn ok(source: &str) -> String {
    let parsed = parse(source);
    assert!(parsed.faults.is_empty(), "{source:?}: {:?}", parsed.faults);
    parsed.code
}

pub(super) fn faults_of(source: &str) -> Vec<FaultTag> {
    parse(source).faults
}

#[test]
fn a_small_program_round_trips() {
    let code = ok("add(a int, b int) int => a + b\n\
             main() {\n x := if a > 1 { 2 } else { 3 }\n for i, el in list { x += el }\n}");
    assert_eq!(
        code,
        "add(a int, b int) int {\n    a + b\n}\n\
             main() none {\n    x := if a > 1 {\n        2\n    } else {\n        3\n    }\n    \
             for i, el in list {\n        x += el\n    }\n}"
    );
}

#[test]
fn imports_go_to_the_file_not_to_the_items() {
    let mut context = AstContext::new();
    let crate_id = context.root();
    let mut factory = SharedStrFactory::new();
    let source = b"import crate.a\nimport (\n .net\n crate.b.{c, d}\n)\nf() {}";
    let ParseOutcome { file, faults } =
        parse_file(source, FileId::ERROR, crate_id, &mut context, &mut factory).unwrap();
    assert_eq!(file.imports.len(), 3);
    assert_eq!(file.items.len(), 1);
    assert!(faults.is_empty());
}

#[test]
fn the_file_keeps_its_id_and_has_no_imports() {
    let mut context = AstContext::new();
    let crate_id = context.root();
    let mut factory = SharedStrFactory::new();
    let ParseOutcome { file, .. } = parse_file(
        b"f() {}",
        FileId::ERROR,
        crate_id,
        &mut context,
        &mut factory,
    )
    .unwrap();
    assert_eq!(file.id, FileId::ERROR);
    assert_eq!(file.items.len(), 1);
    assert_eq!(file.imports.len(), 0);
}

#[test]
fn an_unknown_crate_is_an_error() {
    let mut context = AstContext::new();
    let mut factory = SharedStrFactory::new();
    let result = parse_file(
        b"",
        FileId::ERROR,
        CrateId::ERROR,
        &mut context,
        &mut factory,
    );
    assert!(result.is_err());
}

#[test]
fn empty_input_is_an_empty_file() {
    let parsed = parse("");
    assert_eq!(parsed.items, 0);
    assert!(parsed.faults.is_empty());
    assert_eq!(parse("\n // only a comment\n").items, 0);
}

#[test]
fn leaves_become_expressions() {
    let body = |expression: &str| ok(&format!("f() => {expression}"));
    assert_eq!(body("1"), "f() none {\n    1\n}");
    assert_eq!(body("true"), "f() none {\n    true\n}");
    assert_eq!(body("(a + b) * c"), "f() none {\n    (a + b) * c\n}");
    assert_eq!(body("g(1, x: 2)"), "f() none {\n    g(1, x: 2)\n}");
    assert_eq!(body("this"), "f() none {\n    this\n}");
    assert_eq!(body("_"), "f() none {\n    _\n}");
    assert_eq!(
        body("{ a\n b }"),
        "f() none {\n    {\n        a\n        b\n    }\n}"
    );
}

#[test]
fn if_else_chains() {
    ok("f() { if a { } }");
    ok("f() { if a { } else { } }");
    ok("f() { if a { } else if b { } else if c { } else { } }");
    ok("f() { x := if a { 1 } else { 2 }\n }");
    assert_fault("f() { if { } }", FaultTag::ExpectedExactToken);
    assert_fault("f() { if a b := 1 }", FaultTag::ExpectedExactToken);
    assert_fault("f() { if a { } else }", FaultTag::ExpectedExactToken);
}

#[test]
fn for_loops() {
    ok("f() { for { a := 1 } }");
    ok("f() { for running { b += 1 } }");
    ok("f() { for el in array { a := el } }");
    ok("f() { for i, el in array { index := i } }");
    ok("f() { for mut el in array { el += 1 } }");
    ok("f() { for _ in array { n += 1 } }");
    ok("f() { for (a, b) in pairs { } }");
    ok("f() { for i in 0..10 { } }");
    ok("f() { for a < b { } }");
    assert_fault("f() { for el in { } }", FaultTag::ExpectedExactToken);
}

#[test]
fn a_while_condition_is_not_mistaken_for_a_foreach() {
    let code = ok("f() { for a == b { } }");
    assert!(code.contains("for a == b"), "{code}");
    let code = ok("f() { for a { } }");
    assert!(code.contains("for a") && !code.contains(" in "), "{code}");
}

#[test]
fn a_limited_loop_has_an_else() {
    // the block is the head here, not an endless loop
    let code = ok("f() { for { x } limit 100 { } else { a := 1 } }");
    assert!(
        code.contains("limit 100") && code.contains("else"),
        "{code}"
    );
    let code = ok("f() { port := for limit 10 { break 1 } else { 8080 } }");
    assert!(code.contains("for limit 10"), "{code}");
    ok("f() { for x in xs limit n + 1 { } else { } }");
    ok("f() { for running limit 3 { } else { } }");
}

#[test]
fn a_limit_needs_an_else_and_an_else_needs_a_limit() {
    let parsed = parse("f() { for x in xs limit 100 { }\n y := 1 }");
    assert_eq!(parsed.faults, [FaultTag::LimitWithoutElse]);
    assert!(parsed.code.contains("y := 1"));
    let parsed = parse("f() { for x in xs { } else { }\n y := 1 }");
    assert_eq!(parsed.faults, [FaultTag::ElseWithoutLimit]);
    assert!(parsed.code.contains("y := 1"));
}

#[test]
fn a_block_in_front_of_the_body_is_the_head() {
    let code = ok("f() { for { x } { } }");
    assert!(code.contains("for {"), "{code}");
    // no head: an endless loop; the body is the first block
    let code = ok("f() { for { a := 1 }\n b := 2 }");
    assert!(code.contains("b := 2"), "{code}");
}

#[test]
fn unsupported_primaries_are_one_fault_each() {
    {
        let (source, needle) = ("f() { x := List<int>.new()\n }", FaultTag::Unsupported);
        let faults = faults_of(source);
        assert_eq!(faults, [FaultTag::Unsupported], "{source}: {faults:?}");
        assert_eq!(faults[0], needle, "{source}");
    }
}

#[test]
fn array_and_tuple_literals_print_back() {
    let code = ok(
        "f() {\n a := [1, 2, 3]\n b := (1, \"a\")\n c := (id: 1, name:)\n f := (1,)\n d := [[1], []]\n e := []\n}",
    );
    for line in [
        "a := [1, 2, 3]",
        "b := (1, \"a\")",
        "c := (id: 1, name:)",
        "f := (1,)",
        "d := [[1], []]",
        "e := []",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
}

#[test]
fn literals_take_any_expression_and_continue_as_operands() {
    let code = ok("f() {\n a := [1 + 2, g(x)][0]\n b := (1, 2).len()\n c := [1, 2].copy\n}");
    assert!(code.contains("a := [1 + 2, g(x)][0]"), "{code}");
    assert!(code.contains("(1, 2).len()"), "{code}");
    assert!(code.contains("c := [1, 2].copy"), "{code}");
}

#[test]
fn list_literals_follow_the_newline_and_comma_rules() {
    ok("f() { a := [\n 1,\n 2,\n]\n }");
    ok("f() { a := (\n 1,\n 2\n,)\n }");
    let faults = faults_of("f() { a := [1,\n 2\n]\n }");
    assert_eq!(faults, [FaultTag::NewlineBeforeCloser], "{faults:?}");
    assert_eq!(
        faults_of("f() { a := [1 2] }")[0],
        FaultTag::ExpectedOneOfTokens
    );
    assert_fault("f() { a := [1, 2 }", FaultTag::ExpectedExactToken);
}

#[test]
fn odd_tuples_are_faults() {
    // `.x` is not a variant (lowercase), and a named tuple names every field
    let faults = faults_of("f() { a := .x }");
    assert!(faults[0] == FaultTag::ExpectedExactToken, "{faults:?}");
    assert_fault("f() { a := (id: 1, 2) }", FaultTag::ExpectedIdent);
    assert_fault("f() { a := (1 2) }", FaultTag::ExpectedOneOfTokens);
    // `(1)` is grouping, `()` is the none value
    let code = ok("f() { a := (1)\n b := ()\n }");
    assert!(code.contains("a := 1"), "{code}");
}

#[test]
fn a_brace_after_a_head_opens_its_body() {
    ok("f() { if ready { a := 1 } }");
    ok("f() { if a == b { c := 1 } else if d { e := 1 } }");
    ok("f() { for running { a := 1 } }");
    ok("f() { for el in items { a := el } }");
    ok("f() { for i, el in items { a := el } }");
    ok("f() { match value { _ => 1 } }");
    ok("f() { for x in a..b { c := x } }");
}

#[test]
fn generic_arguments_print_back() {
    let code = ok(
        "f() {\n a := parse<int>(\"1\")\n b := pair<int, str>(1, \"a\")\n c := Point<int>(x: 1, y: 2)\n d := map<str, List<int>>(x)\n e := obj.convert<u8>(1)\n f := Wrapper<int>(..)\n}",
    );
    for line in [
        "a := parse<int>(\"1\")",
        "b := pair<int, str>(1, \"a\")",
        "c := Point<int>(x: 1, y: 2)",
        "d := map<str, List<int>>(x)",
        "e := obj.convert<u8>(1)",
        "f := Wrapper<int>(..)",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
}

#[test]
fn spaced_angle_brackets_stay_comparisons() {
    let code = ok("f() { a := x < y\n b := x < y && y > (z)\n c := f(a < b, c > (d)) }");
    assert!(code.contains("a := x < y"), "{code}");
    assert!(code.contains("c := f(a < b, c > d)"), "{code}");
    assert!(!code.contains("c := f<"), "{code}");
}

#[test]
fn generic_arguments_need_a_call_or_a_literal_after_them() {
    // `f<int>.x` reads as a generic type, whose static members are not supported yet
    let faults = faults_of("f() { a := List<int>.new() }");
    assert_eq!(faults, [FaultTag::Unsupported], "{faults:?}");
    // `<>` is never empty
    assert_fault("f() { a := f<>(1) }", FaultTag::EmptyTypeArguments);
}

#[test]
fn a_path_may_be_a_type_argument_of_a_call() {
    let code =
        ok("f() { g<field.ty>()\n x := p.q<a.B, info.inner>(1)\n c := f(a < b.c, d.e > (g)) }");
    assert!(code.contains("g<field.ty>()"), "{code}");
    assert!(code.contains("p.q<a.B, info.inner>(1)"), "{code}");
    assert!(code.contains("f(a < b.c, d.e > g)"), "{code}");
}

#[test]
fn casts_work_on_generic_types() {
    let code = ok("f() { a := List<int>.(x)\n b := Map<str, int>.()\n }");
    assert!(code.contains("a := List<int>.(x)"), "{code}");
    assert!(code.contains("b := Map<str, int>.()"), "{code}");
}

#[test]
fn shift_assignments_desugar_like_the_others() {
    let code = ok("f() { mut a := 1\n a <<= 2\n a >>= 1\n }");
    assert!(code.contains("a <<= 2"), "{code}");
    assert!(code.contains("a >>= 1"), "{code}");
}

#[test]
fn tuple_fields_are_named_by_position() {
    let code = ok("f() { a := t.0\n b := t.1.name\n c := pairs[0].0\n d := g().2\n }");
    for line in ["a := t.0", "b := t.1.name", "c := pairs[0].0", "d := g().2"] {
        assert!(code.contains(line), "{line}\n{code}");
    }
    let faults = faults_of("f() { a := t.0.1 }");
    assert_eq!(faults, [FaultTag::ChainedTupleIndex], "{faults:?}");
    assert!(faults[0] == FaultTag::ChainedTupleIndex, "{faults:?}");
    ok("f() { a := (t.0).1 }");
}

#[test]
fn number_literals_in_every_base() {
    let code =
        ok("f() { a := 0xFF\n b := 0b1010\n c := 0o17\n d := 1_000\n e := 2e3\n g := 1.5e-2 }");
    assert!(code.contains("a := 255"), "{code}");
    assert!(code.contains("b := 10"), "{code}");
    assert!(code.contains("c := 15"), "{code}");
    assert!(code.contains("d := 1000"), "{code}");
    assert!(code.contains("e := 2000"), "{code}");
    assert!(code.contains("g := 0.015"), "{code}");
}

#[test]
fn the_printer_keeps_loop_modifiers_and_parameter_defaults() {
    let code = ok(
        "f(a int, b int = 2) {\n for running { x := 1 }\n for mut el in items { x := el }\n for i, mut el in items { x := el }\n}",
    );
    assert!(code.contains("f(a int, b int = 2)"), "{code}");
    assert!(code.contains("for running {"), "{code}");
    assert!(code.contains("for mut el in items {"), "{code}");
    assert!(code.contains("for i, mut el in items {"), "{code}");
}

#[test]
fn a_lexer_fault_is_not_reported_a_second_time_by_the_parser() {
    let faults = faults_of("f() { a := 0x\n }");
    assert_eq!(faults, [FaultTag::Token], "{faults:?}");
    assert_literal_fault("f() { a := 0x\n }", ParseTag::NoDigitsAfterPrefix);
}

#[test]
fn match_arms_can_jump() {
    let code = ok(
        "f() {\n for el in items {\n match el {\n 0 => break,\n 1 => continue,\n 2 => return,\n 3 => return 1 + 2,\n _ => g(el),\n }\n }\n}",
    );
    for line in [
        "0 => break,",
        "1 => continue,",
        "2 => return,",
        "3 => return 1 + 2,",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
}

#[test]
fn a_jump_arm_ends_at_the_line_and_cannot_take_a_value() {
    // a bare `return` does not swallow the next arm
    let code = ok("f() { match x {\n 0 => return\n 1 => 2\n } }");
    assert!(code.contains("0 => return"), "{code}");
    assert!(code.contains("1 => 2"), "{code}");
    // a jump is not an operand
    assert_fault("f() { x := 1 + return }", FaultTag::ExpectedExactToken);
}

#[test]
fn a_cast_definition_can_build_a_struct() {
    let code = ok(
        "Data::{\n This.(text str) => This(text:, ..)\n This.() => This(text: str.EMPTY, ..)\n}",
    );
    assert!(code.contains("This(text: text, ..)"), "{code}");
    assert!(code.contains("This(text: str.EMPTY, ..)"), "{code}");
}

#[test]
fn type_declarations_are_items_followed_by_their_methods() {
    let mut context = AstContext::new();
    let crate_id = context.root();
    let mut factory = SharedStrFactory::new();
    let source =
        b"struct S(a int)::{ f(&this) => 1 }\nenum U(A, B(int))\nenum E as u8 (X = 1, Y)\ng() {}";
    let ParseOutcome { file, faults } =
        parse_file(source, FileId::ERROR, crate_id, &mut context, &mut factory).unwrap();
    assert!(faults.is_empty(), "{faults:?}");
    // struct, its method, two enums, g
    assert_eq!(file.items.len(), 5);
}

#[test]
fn type_declarations_print_back() {
    let code = ok(
        "pub struct Data(\n text str,\n mut(crate) value int = 1,\n)\nenum U(\n A,\n B(int),\n C(x int),\n)\nenum E as u8 (\n X = 1,\n Y,\n)",
    );
    assert_eq!(
        code,
        "pub struct Data(\n    text str,\n    mut(crate) value int = 1,\n)\nenum U(\n    A,\n    B(int),\n    C(x int),\n)\nenum E as u8 (\n    X = 1,\n    Y,\n)"
    );
}

#[test]
fn view_types_print_back() {
    let code = ok(
        "struct Line&(\n path &str,\n)\nenum Token&(\n Ident(&str),\n)\nstruct Pair&['a, 'b: 'a](\n a &'a int,\n b &'b int,\n)\nstruct Iter<T>&(\n items [&]T,\n)\nf(l Line&) ?Token&'a => l",
    );
    assert_eq!(
        code,
        "struct Line&(\n    path &str,\n)\nenum Token&(\n    Ident(&str),\n)\nstruct Pair&['a, 'b: 'a](\n    a &'a int,\n    b &'b int,\n)\nstruct Iter<T>&(\n    items [&]T,\n)\nf(l Line&) ?Token&'a {\n    l\n}"
    );
}

#[test]
fn enum_payloads_print_back() {
    let code = ok(
        "enum Expr(\n Num(f64),\n Neg(*Expr&),\n Binary(op BinOp, left *Expr&, right *Expr&),\n Call(name &str, args [dyn]Expr&),\n Stop,\n)",
    );
    assert_eq!(
        code,
        "enum Expr(\n    Num(f64),\n    Neg(*Expr&),\n    Binary(op BinOp, left *Expr&, right *Expr&),\n    Call(name &str, args [dyn]Expr&),\n    Stop,\n)"
    );
    let code = ok("enum Packet as u8 (\n Ping(u16) = 7,\n Data([dyn]u8),\n)");
    assert_eq!(
        code,
        "enum Packet as u8 (\n    Ping(u16) = 7,\n    Data([dyn]u8),\n)"
    );
}

#[test]
fn contracts_print_back_one_clause_per_line() {
    let code = ok(
        "pub split(total int, parts int) [dyn]int\n    requires total >= 0\n    requires.debug parts > 0\n    ensures result.len() == parts\n    ensures result is Some(m) implies m == old(total)\n{\n    total\n}",
    );
    for line in [
        "requires total >= 0\n",
        "requires.debug parts > 0\n",
        "ensures result.len() == parts\n",
        "ensures (result is Some(m)) implies (m == old(total))\n",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
    assert!(code.contains("\n{\n"), "{code}");
}

#[test]
fn holds_and_invariants_follow_the_fields() {
    let code = ok(
        "pub struct Store(dir Dir) holds fs\npub struct App(a Store, b Clock) holds fs, clock\nstruct Period(start int, end int)\n    invariant start < end\n    invariant.test start != 0\n::{ len(&this) int => 1 }",
    );
    assert!(
        code.contains("pub struct Store(\n    dir Dir,\n) holds fs"),
        "{code}"
    );
    assert!(code.contains(") holds fs, clock"), "{code}");
    assert!(code.contains("    invariant start < end\n"), "{code}");
    assert!(code.contains("    invariant.test start != 0"), "{code}");
    assert!(code.contains("Period::len(&this) int"), "{code}");
    // the `::` on the line after the invariants still belongs to the type
    ok("struct P(a int)\n    invariant a > 0\n::impl AutoClone{}");
    // without an invariant a `::` on a new line is not a method block
    assert_fault(
        "struct P(a int)\n::impl AutoClone{}",
        FaultTag::ExpectedItem,
    );
    ok("enum Mode(A, B) holds fs");
}

#[test]
fn trait_laws_print_back() {
    let code = ok(
        "trait Combine {\n unit() This\n law leftUnit(a This) { assert(a == a) }\n law commutative(a This, b This) { assert(a == b implies b == a) }\n}",
    );
    assert!(code.contains("law leftUnit(a This) {"), "{code}");
    assert!(code.contains("law commutative(a This, b This) {"), "{code}");
    // `law` is an ordinary method name when it is called
    ok("trait T { law() int }");
}

#[test]
fn contracts_on_methods_and_required_trait_methods() {
    let code = ok(
        "Stack::push(&mut this, x int)\n    ensures this.len() == old(this.len()) + 1\n{ }\ntrait T {\n push(&mut this, x int)\n     requires x > 0\n}",
    );
    assert!(
        code.contains("ensures this.len() == (old(this.len()) + 1)"),
        "{code}"
    );
    assert!(code.contains("requires x > 0"), "{code}");
}

#[test]
fn a_function_named_like_a_clause_is_still_a_function() {
    ok("requires() { }\nf() { ensures(1) }");
}

#[test]
fn parameters_take_mut_and_attributes() {
    let code = ok("f(mut h u64, #[x] b [&]u8, c int = 1) {}");
    assert!(code.contains("f(mut h u64, #[x]\n"), "{code}");
    assert!(code.contains("mut h u64"), "{code}");
    assert!(code.contains("b [&]u8"), "{code}");
}

#[test]
fn unsized_slice_types_print_back() {
    let code = ok("f(a &[..]u8) {}\ng() { x := [..]u8.(&s) }");
    assert!(code.contains("a &[..]u8"), "{code}");
    assert!(code.contains("[..]u8.(&s)"), "{code}");
}

#[test]
fn traits_take_generics_and_supertraits() {
    let code = ok("pub trait Combine<T>: Clone + Eq {\n unit() This\n}");
    assert!(
        code.contains("pub trait Combine<T>: Clone + Eq {"),
        "{code}"
    );
    assert_fault("trait A: { }", FaultTag::ExpectedType);
}

#[test]
fn traits_declare_associated_types() {
    let code = ok(
        "trait Get {\n type Item\n type Key: Clone + Eq\n type Output := int\n get(&this) This.Item\n}",
    );
    for line in [
        "type Item\n",
        "type Key: Clone + Eq\n",
        "type Output := int\n",
        "get(&this) This.Item",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
}

#[test]
fn generators_print_back() {
    let code = ok(
        "f() {\n a := [for s in lex(x) => s.token]\n b := List.[for i, el in list => (i, el)]\n c := [dyn]&str.[for line.split(\",\")]\n d := []u8.[for _ in 3 => 0]\n e := [for 4]\n g := [for el in xs => [for y in el => y]]\n}",
    );
    for line in [
        "a := [for s in lex(x) => s.token]",
        "b := List.[for i, el in list => (i, el)]",
        "c := [dyn]&str.[for line.split(\",\")]",
        "d := []u8.[for _ in 3 => 0]",
        "e := [for 4]",
        "g := [for el in xs => [for y in el => y]]",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
}

#[test]
fn bad_generators_are_faults() {
    // an expression followed by `=>` has no pattern
    let faults = faults_of("f() { a := [for 3 => 0] }");
    assert!(faults.contains(&FaultTag::MissingForPattern), "{faults:?}");
    assert_fault("f() { a := [for x in xs] }", FaultTag::ExpectedExactToken);
    assert_fault(
        "f() { a := [for x in xs => ] }",
        FaultTag::ExpectedExactToken,
    );
}

#[test]
fn closures_print_back() {
    let code = ok(
        "f() {\n a := xs.map(Fn{it * 2})\n b := xs.fold(0, Fn{acc, x => acc + x})\n c := Fn{=> 1}\n d := Fn{(i, _) => i}\n e := Fn{a int, b int => a + b}\n g := xs.map(Fn{x => xs.map(Fn{it + x})})\n}",
    );
    for needle in [
        "xs.map(Fn{\n",
        "acc, x =>",
        "c := Fn{\n        =>",
        "(i, _) =>",
        "a int, b int =>",
        "it + x",
    ] {
        assert!(code.contains(needle), "{needle}\n{code}");
    }
}

#[test]
fn a_match_inside_a_closure_body_is_not_its_parameter_list() {
    let code = ok("f() { a := Fn{ match it { .A => 1, _ => 2 } } }");
    assert!(!code.contains("=>\n        match"), "{code}");
}

#[test]
fn a_function_declared_in_a_closure_body_is_not_its_parameter_list() {
    // review, Major: the `=>` of the nested function was taken for the closure's own
    let code = ok("f() {\n g(Fn{ sq(x int) int => x * x\n sq(it) })\n}");
    assert!(code.contains("sq(x int) int"), "{code}");
    assert!(!code.contains("sq(x int) int =>\n"), "{code}");
    assert!(code.contains("sq(it)"), "{code}");
    // an `=>` on a later line is never the parameter list
    let code = ok("f() {\n g(Fn{ a := 1\n h(Fn{y => y}) })\n}");
    assert!(code.contains("a := 1"), "{code}");
}

#[test]
fn closure_parameters_may_be_destructures_or_span_lines() {
    let code = ok("f() { g(Fn{ Run(result:, ..) => result }) }");
    assert!(code.contains("Run(result:, ..) =>"), "{code}");
    let code = ok("f() { g(Fn{ a,\n b => a + b }) }");
    assert!(code.contains("a, b =>"), "{code}");
}

#[test]
fn bad_closures_are_faults() {
    for (source, kind) in [
        ("f() { a := Fn{} }", FaultTag::EmptyClosure),
        ("f() { a := Fn{a, => a} }", FaultTag::DanglingClosureComma),
    ] {
        assert_fault(source, kind);
    }
    // `Fn` is an ordinary name without a brace touching it
    ok("f() { a := Fn\n }");
}

#[test]
fn a_payload_item_takes_attributes() {
    let code = ok("enum ParseFault&(\n Lex(#[from] LexFault),\n Pair(#[from] A, B),\n)");
    assert!(code.contains("Lex(#[from] LexFault),"), "{code}");
    assert!(code.contains("Pair(#[from] A, B),"), "{code}");
    let faults = faults_of("enum Shape (Rect(#[from] w int, h int))");
    assert!(
        faults.contains(&FaultTag::NamedPayloadAttribute),
        "{faults:?}"
    );
}

#[test]
fn enum_payload_fields_are_all_named_or_none() {
    let parsed = parse("enum Shape (Rect(w int, int))");
    assert!(
        parsed.faults.contains(&FaultTag::MixedPayloadFields),
        "{:?}",
        parsed.faults
    );
}

#[test]
fn variant_chains_and_inferred_variants() {
    let body = |expression: &str| ok(&format!("f() => {expression}"));
    assert_eq!(
        body("n.None{0}"),
        "f() none {\n    n.None{\n        0\n    }\n}"
    );
    assert_eq!(
        body("res.Ok{it}.Err{0}"),
        "f() none {\n    res.Ok{\n        it\n    }.Err{\n        0\n    }\n}"
    );
    assert_eq!(
        body("res->Err{AppFault.from}.Ok{it}.else{0}"),
        "f() none {\n    res->Err{\n        AppFault.from\n    }.Ok{\n        it\n    }.else{\n        0\n    }\n}"
    );
    assert_eq!(
        body("res.Err{ e => log(e) }"),
        "f() none {\n    res.Err{\n        e =>\n        log(e)\n    }\n}"
    );
    assert_eq!(body(".Circle(3)"), "f() none {\n    .Circle(3)\n}");
    assert_eq!(
        body("Err(.Rect(w: 1, h: 2))"),
        "f() none {\n    Err(.Rect(w: 1, h: 2))\n}"
    );
    assert_eq!(body(".Empty"), "f() none {\n    .Empty\n}");
}

#[test]
fn a_variant_block_needs_its_brace_touching_the_name() {
    // `x.Foo {` is a field `Foo`, then a block
    let parsed = parse("f() { if a.B {\n 1 } }");
    assert!(!parsed.code.contains("VariantAccess"), "{}", parsed.code);
}

#[test]
fn impls_print_back() {
    // after a declaration, in a block, compact, stacked and with an associated type
    let code = ok(
        "struct Span(\n pub start uint,\n)::impl AutoClone{}\nenum E(\n A,\n)::impl Display {\n fmt(&this) => 1\n}",
    );
    assert!(code.contains("Span::impl AutoClone {}"), "{code}");
    assert!(code.contains("E::impl Display {"), "{code}");
    assert!(code.contains("fmt(&this)"), "{code}");

    let code = ok(
        "Data::{\n impl const Len len(&this) uint => this.len\n impl AutoClone{}\n impl(Debug, Clone) {}\n value(&this) int => 1\n}",
    );
    assert!(code.contains("Data::impl const Len {"), "{code}");
    assert!(code.contains("Data::impl AutoClone {}"), "{code}");
    assert!(code.contains("Data::impl(Debug, Clone) {}"), "{code}");
    assert!(code.contains("value(&this) int"), "{code}");

    let code = ok(
        "Lexer::impl Iterator {\n type Item := Res<int, LexFault>\n next(&mut this) ?int => 1\n}",
    );
    assert!(code.contains("type Item := Res<int, LexFault>"), "{code}");

    let code = ok("Wrapper<T>::impl From<T>{ This.(v T) => This(v:) }");
    assert!(code.contains("impl From<T>"), "{code}");
}

#[test]
fn bad_impls_are_faults() {
    for (source, kind) in [
        ("Data::impl() {}", FaultTag::EmptyStackedImpl),
        ("Data::impl(Debug) { x() {} }", FaultTag::StackedImplBody),
    ] {
        assert_fault(source, kind);
    }
}

#[test]
fn casts_to_every_kind_of_type() {
    let body = |expression: &str| ok(&format!("f() => {expression}"));
    let line = |expression: &str| format!("f() none {{\n    {expression}\n}}");
    for case in [
        "int.('a')",
        "int.()",
        "[dyn]f64.()",
        "[dyn]f64.[7.0, 9.0]",
        "[dyn]Spanned&.()",
        "Token&.(x)",
        "List<int>.[1, 2]",
        "<&str>.(s)",
        "<*int>.()",
        "<?Mode>.(m)",
        "[]u8.(&text)",
    ] {
        assert_eq!(body(case), line(case), "{case}");
    }
}

#[test]
fn path_types_keep_their_dots() {
    assert_eq!(
        ok("f(a Ast.File) This.Output => a"),
        "f(a Ast.File) This.Output {\n    a\n}"
    );
}

#[test]
fn traits_print_back() {
    let code = ok("pub trait Shape {\n area(&this) int\n name(&this) str => 1\n}");
    assert_eq!(
        code,
        "pub trait Shape {\n    area(&this) int\n    name(&this) str {\n        1\n    }\n}"
    );
    assert_eq!(ok("trait T {}"), "trait T {}");
}

#[test]
fn cast_uses() {
    let body = |expression: &str| ok(&format!("f() => {expression}"));
    assert_eq!(body("int.('a')"), "f() none {\n    int.('a')\n}");
    assert_eq!(body("int.()"), "f() none {\n    int.()\n}");
    assert_eq!(body("Data.(x + 1)"), "f() none {\n    Data.(x + 1)\n}");
    assert_eq!(
        body("u8.(a) + u8.(b)"),
        "f() none {\n    u8.(a) + u8.(b)\n}"
    );
    ok("f() { x := int.('a')\n y := float.()\n }");
    ok("f() { g(int.(x), 2) }");
    // a cast is an operand: postfix applies
    ok("f() => int.(x).copy");
}

#[test]
fn a_cast_use_needs_the_dot_and_the_paren_to_touch() {
    // not a cast, and a tuple literal cannot follow an operand: faults, but no hang
    for source in ["f() => int .(x)", "f() => int. (x)"] {
        assert_fault(source, FaultTag::ExpectedStatementEnd);
    }
}

#[test]
fn a_cast_takes_at_most_one_value() {
    let faults = faults_of("f() => int.(1, 2)");
    assert_eq!(faults, [FaultTag::CastValueCount], "{faults:?}");
    assert!(faults[0] == FaultTag::CastValueCount);
}

#[test]
fn cast_definitions_print_back() {
    let code = ok("Data::{\n This.(name str) => 1\n This.() => 2\n}\nu8::This.(c char) { 3 }");
    assert!(code.contains("Data.(name str) {"), "{code}");
    assert!(code.contains("Data.() {"), "{code}");
    assert!(code.contains("u8.(c char) {"), "{code}");
}

#[test]
fn match_expressions() {
    let code = ok(
        "f() {\n x := match a {\n 1 | 2 => 10,\n n if n > 5 => { n * 2 }\n 5..=9 => 0\n _ => -1,\n }\n }",
    );
    assert!(code.contains("match a {"), "{code}");
    assert!(code.contains("1 | 2 => 10,"), "{code}");
    assert!(code.contains("n if n > 5 =>"), "{code}");
    assert!(code.contains("5..=9 => 0,"), "{code}");
    assert!(code.contains("_ => -1,"), "{code}");

    // a match is an expression statement, and a tail expression
    ok("f() => match a { _ => 1 }");
    ok("f() {\n match a { 1 => b(), _ => c() }\n }");
    ok("f() { match a { } }");
}

#[test]
fn a_bad_match_arm_does_not_hide_later_statements() {
    let parsed = parse("f() {\n x := match a {\n 1 => 1\n ) => 2\n _ => 3\n }\n y := 1\n }");
    assert_eq!(parsed.faults, [FaultTag::ExpectedExactToken]);
    assert!(parsed.code.contains("y := 1"), "{}", parsed.code);
    assert!(parsed.code.contains("_ => 3"), "{}", parsed.code);
}

#[test]
fn faults_do_not_hide_later_items() {
    let parsed = parse("a() { x := List<int>.new() }\nb() {}\nc(q) {}\nd() {}");
    assert!(parsed.faults.len() >= 2, "{:?}", parsed.faults);
    assert_eq!(
        parsed.faults,
        [FaultTag::Unsupported, FaultTag::ExpectedType]
    );
    assert!(parsed.code.contains("b() none"));
    assert!(parsed.code.contains("d() none"));
}

#[test]
fn lexer_faults_and_parser_faults_land_in_the_crate() {
    // `#` is not a token: the lexer reports it, the parser still finishes the file
    let parsed = parse("f() { a := 1 }\ng() { b := # }");
    assert_eq!(parsed.faults, [FaultTag::ExpectedExactToken]);
    assert!(parsed.code.contains("f() none"));
}

#[test]
fn all_items_of_a_file_are_returned_in_order() {
    let parsed =
        parse("const MAX u8 := 10\nData::{\n a(&this) => 1\n b(&this) => 2\n}\nmain() {}\n");
    assert!(parsed.faults.is_empty(), "{:?}", parsed.faults);
    assert_eq!(parsed.items, 4);
}

#[test]
fn deep_nesting_is_a_fault_not_a_stack_overflow() {
    let source = format!("f() => {}1{}", "(".repeat(5000), ")".repeat(5000));
    let faults = faults_of(&source);
    assert!(faults.contains(&FaultTag::NestedTooDeeply), "{faults:?}");

    let source = format!("f() {}{}", "{ if a ".repeat(2000), "}".repeat(2000));
    let faults = faults_of(&source);
    assert!(faults.contains(&FaultTag::NestedTooDeeply));
}

#[test]
fn every_prefix_of_a_program_terminates() {
    let source = "pub add<T: A>(a T, b int = 1) T where T: B {\n x := if a > 1 { 2 } else if b { 3 } else { 4 }\n \
             for i, el in list { x += el.len() }\n for { break }\n y := (a + b) * c[0]?\n return x\n}\n\
             const MAX u8 := 10\nData::{\n a(&this) => this.v\n}\nstruct S";
    for end in 0..=source.len() {
        if source.is_char_boundary(end) {
            let _ = parse(&source[..end]);
        }
    }
}

#[test]
fn garbage_terminates() {
    for source in [
        "} ) ] ( {",
        "{{{{",
        "))))",
        "f(",
        "f() {",
        "if",
        "for",
        "a b c d",
        "::",
        "<>",
        "f<",
        ".. ..",
        "@@@",
    ] {
        let _ = parse(source);
    }
}

#[test]
fn an_import_may_be_public() {
    assert_eq!(
        ok(
            "pub import .net\npub(crate) import crate.a.{b, c}\npub(this) import crate.x\nimport crate.y\nf() {}"
        ),
        "pub import .net\npub(crate) import crate.a.{b, c}\npub(this) import crate.x\nimport crate.y\nf() none {}"
    );
}

#[test]
fn a_public_group_import_makes_every_path_public() {
    let code = ok("pub import (\n crate.a\n crate.b.{c, d.{e}}\n)\nf() {}");
    assert_eq!(code.matches("pub import").count(), 3, "{code}");
}

#[test]
fn a_visibility_on_an_import_must_be_followed_by_a_path() {
    assert_fault("pub import", FaultTag::InvalidInImport);
}

#[test]
fn a_generic_parameter_may_have_a_default() {
    let code = ok("pub trait PartialEq<Right = This> {\n eq(&this, other &Right) bool\n}");
    assert!(code.contains("PartialEq<Right = This>"), "{code}");
    let code = ok("struct Pair<A, B = A>(a A, b B)");
    assert!(code.contains("Pair<A, B = A>"), "{code}");
    let code = ok("f<T: Display = int>(v T) {}");
    assert!(code.contains("<T: Display = int>"), "{code}");
    assert_fault("struct S<T =>(a T)", FaultTag::ExpectedOneOfTokens);
}

#[test]
fn trait_methods_take_attributes() {
    let code = ok(
        "pub trait P {\n eq(&this, o &int) bool\n #[inline]\n ne(&this, o &int) bool => !this.eq(o)\n}",
    );
    assert!(code.contains("#[inline]"), "{code}");
    let code = ok("Data::{\n #[inline]\n pub len(this) uint => 1\n}");
    assert!(code.contains("#[inline]"), "{code}");
}

#[test]
fn an_operator_attribute_binds_a_trait_method() {
    // GRAMMAR 5.15 (O143): two attributes on one line, one with a string argument
    let code = ok(
        "pub trait PartialOrd<Right = This> {\n partialCmp(&this, other &Right) ?Ordering\n #[inline] #[operator(\"<\")]\n lt(&this, other &Right) bool => this.partialCmp(other) is Some(.Less)\n}",
    );
    assert!(code.contains("#[operator(\"<\")]"), "{code}");
    assert!(code.contains("#[inline]"), "{code}");
}

#[test]
fn a_broken_statement_does_not_lose_the_function_or_the_next_item() {
    // review P1: recovery used to take the block's `}` for the closer of the stray `(`
    let parsed = parse("main() {\n x := ) (\n}\nnext() {}");

    assert_eq!(parsed.faults, [FaultTag::ExpectedExactToken]);
    assert_eq!(parsed.items, 2, "{}", parsed.code);
    assert!(parsed.code.contains("next()"), "{}", parsed.code);
}

#[test]
fn a_stray_closer_in_the_arguments_does_not_end_the_function() {
    let parsed = parse("main() {\n f(a, [b }\n}\nnext() {}");

    // the `]` that is missing, and the `}` that is one too many
    assert_eq!(
        parsed.faults,
        [FaultTag::ExpectedExactToken, FaultTag::ExpectedItem]
    );
    assert_eq!(parsed.items, 2, "{}", parsed.code);
}

#[test]
fn a_brace_in_a_condition_is_never_a_variant_block() {
    // review P2 / GRAMMAR 5.4 (O102): the `{` is the block of the `if`
    assert_fault(
        "main() {\n if opt.Some{it > 0}.else{ false } { go() }\n}",
        FaultTag::ExpectedStatementEnd,
    );

    let field = parse("main() {\n if c == Color.Red{ go() }\n}");
    assert!(field.faults.is_empty(), "{:?}", field.faults);
    assert!(field.code.contains("Color.Red"), "{}", field.code);

    let looped = parse("main() {\n for xs.Some{ go() }\n}");
    assert!(looped.faults.is_empty(), "{:?}", looped.faults);
}

#[test]
fn a_variant_block_in_parentheses_in_a_condition_is_one() {
    let code = ok("main() {\n if (opt.Some{it > 0}.else{ false }) { go() }\n}");

    assert!(code.contains(".Some{"), "{code}");
}

#[test]
fn a_variant_block_in_a_body_or_in_brackets_inside_a_condition_is_still_one() {
    ok("main() {\n x := opt.Some{it}.else{ 0 }\n}");
    ok("main() {\n if f(opt.Some{it}.else{ 0 }) > 1 { go() }\n}");
}

#[test]
fn an_invariant_may_use_a_variant_block() {
    // no block follows an invariant, so the `{` is not the one of a condition (tally uses this)
    ok("struct Ledger(total int)\n    invariant sumOf(total).Some{it.isZero()}.else{false}\n");
}

#[test]
fn a_contract_may_use_a_variant_block_and_still_ends_at_the_body() {
    let code = ok(
        "f(a int) int\n    requires a > 0\n    ensures result.Some{it > 0}.else{ false }\n{\n    a\n}",
    );

    assert!(code.contains("ensures"), "{code}");
}

#[test]
fn mut_on_a_function_is_a_fault_at_every_level() {
    // O118: the modifiers of a function are `const` and `unsafe`
    assert_fault("mut add() {}", FaultTag::MutOnFunction);
    assert_fault("pub mut add() {}", FaultTag::MutOnFunction);
    assert_fault("f() {\n mut g() {}\n}", FaultTag::MutOnFunction);
    assert!(faults_of("const add() => 1").is_empty());
}

/// GRAMMAR 5.7: a struct is built by a call, `Data(x: 1)`, and a `{` in expression position is a block.
#[test]
fn braces_after_a_name_build_nothing() {
    for source in ["f() { a := Data{x: 1} }", "f() { a := Data{..} }"] {
        assert_fault(source, FaultTag::ExpectedStatementEnd);
    }
    // after type arguments only a call may follow
    assert_fault(
        "f() { a := Point<int>{x: 1} }",
        FaultTag::ExpectedExactToken,
    );
}

/// GRAMMAR 2.7 (O111): `union` is not a keyword.
#[test]
fn union_is_an_ordinary_name() {
    ok("f() { union := 1 }");
    assert_fault("union Shape(Empty)", FaultTag::ExpectedItem);
}

#[test]
fn a_member_type_stands_in_the_block_of_its_owner() {
    for source in [
        "struct MyMap(values []This.Entry)::{\n struct Entry(key str, value int)\n first(&this) &This.Entry => &this.values[0]\n}",
        "struct MyMap(n int)::{\n pub struct Entry(key str)::{ k(&this) int => 1 }\n pub(crate) enum State (A, B)\n type Entries := [dyn]This.Entry\n}",
        "enum Shape (Circle)::{ struct Size(r int) }",
        "struct Map<K, V>(n int)::{ struct Entry(key K, value V) }",
        "show(e &Map<str, int>.Entry) {}",
        "Map<K, V>.Entry::impl Report {}",
    ] {
        let code = ok(source);
        assert_eq!(ok(&code), code, "{source}");
    }
}

#[test]
fn a_member_type_elsewhere_or_with_parameters_is_a_fault() {
    for source in [
        "MyMap::{ struct Entry(key str) }",
        "Map<K, V>::{ enum State (A, B) }",
        "struct S(n int)\nS::impl Report { type E := int\n struct X(a int) }",
        "struct A(n int)::{ struct B(n int)::{ struct C(n int) } }",
    ] {
        assert_fault(source, FaultTag::MisplacedMemberType);
    }
    for source in [
        "struct Bag<T>(n int)::{ struct Slot<U>(a U) }",
        "struct Bag(n int)::{ type Slot<U> := [dyn]U }",
        "show(e &Map<str, int>.Entry<int>) {}",
    ] {
        assert_fault(source, FaultTag::GenericMemberType);
    }
}

#[test]
fn a_path_may_start_at_a_root() {
    for source in [
        "f() => crate.a.add(1, 2)",
        "f() => crate.this.helper()",
        "f() {\n crate.a.count = extern.a.b\n}",
    ] {
        let code = ok(source);
        assert_eq!(ok(&code), code, "{source}");
    }
    for source in ["f() => crate", "f() => crate.", "f() => extern + 1"] {
        assert_fault(source, FaultTag::ExpectedExactToken);
    }
}

#[test]
fn a_method_head_may_start_at_a_root() {
    for source in [
        "crate.a.Point::make() Point {}",
        "crate.this.Point::{ make() {} }",
        "extern.a.Point::impl Show {}",
    ] {
        let code = ok(source);
        assert_eq!(ok(&code), code, "{source}");
    }
}

#[test]
fn a_modifier_on_a_declaration_is_a_fault_and_the_declaration_still_parses() {
    let declarations = [
        "struct P(x int)",
        "enum E (A, B)",
        "trait T {}",
        "type A := int",
        "import std.fmt",
        "extern \"C\" ( unsafe f() )",
        "P::{}",
    ];
    for declaration in declarations {
        for modifier in ["mut", "const", "unsafe", "async", "pub mut"] {
            // never a panic, always a fault, and what follows is still read
            let source = format!("{modifier} {declaration}\nnext() {{}}");
            let parsed = parse(&source);
            assert!(!parsed.faults.is_empty(), "{source}");
            assert!(parsed.code.contains("next()"), "{source}\n{}", parsed.code);

            parse(&format!("f() {{ {modifier} {declaration} }}"));
        }
    }

    let parsed = parse("mut struct P(x int)");
    assert_eq!(parsed.faults, [FaultTag::ModifierInvalidInStatement]);
    assert_eq!(parsed.items, 1, "{}", parsed.code);
}

#[test]
fn an_f_string_prints_back() {
    let code = ok("f() {\n    x := f\"a {{b}} {c.d(1)} {e:?} {g:>4} {\"h\"}\\n\"\n}");

    assert!(
        code.contains("f\"a {{b}} {c.d(1)} {e:?} {g:>4} {\"h\"}\\n\""),
        "{code}"
    );
}

#[test]
fn a_hole_of_an_f_string_is_one_expression() {
    for source in ["f\"{}\"", "f\"{a b}\"", "f\"a } b\""] {
        let parsed = parse(&format!("f() {{\n    x := {source}\n}}"));
        assert!(!parsed.faults.is_empty(), "{source}: {}", parsed.code);
    }
}

#[test]
fn generics_in_front_head_a_method_block_too() {
    let code = ok("<T> [..]T::{ count(&this) uint => this.len() }");
    assert!(code.contains("count<T>"), "{code}");
}
