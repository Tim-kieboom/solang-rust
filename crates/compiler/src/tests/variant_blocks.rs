//! Variant blocks (GRAMMAR 5.8): a chain of `.Variant{..}` with an optional `.else{..}`.

use interpreter::{RunError, Value};
use typeck::TypeFaultTag;

use super::{
    enums::assert_faults,
    interpreter::{assert_run, returns},
};

const TOKEN: &str = "enum Token (Ident(int), Keyword(int), Space, Comment)\n";

fn token(rest: &str) -> String {
    format!("{TOKEN}{rest}")
}

#[test]
fn a_none_payload_left_out_unwraps_the_other_variant() {
    returns(
        "g(o ?int) int => o.None{0}\nf() int => g(Some(3)) * 10 + g(None)",
        Value::Int(30),
    );
}

#[test]
fn a_block_that_leaves_makes_an_early_exit() {
    returns(
        "g(r Res<int, int>) int {\n    v := r.Err{ return it * 100 }\n    v + 1\n}\n\
         f() int => g(Ok(1)) + g(Err(3))",
        Value::Int(302),
    );
}

#[test]
fn a_chain_that_names_every_variant_is_like_a_match() {
    returns(
        "g(r Res<int, int>) int => r.Ok{it}.Err{ x => -x }\n\
         f() int => g(Ok(7)) * 10 + g(Err(2))",
        Value::Int(68),
    );
}

#[test]
fn an_else_handles_every_other_variant() {
    returns(
        &token(
            "g(t Token) int => t.Ident{it}.Keyword{it * 2}.else{ -1 }\n\
             f() int => g(Token.Ident(5)) * 10000 + g(Token.Keyword(6)) * 100 + g(Token.Space)",
        ),
        Value::Int(51199),
    );
}

#[test]
fn a_none_payload_that_remains_makes_a_statement() {
    returns(
        "f() int {\n    mut sum := 0\n    a := Some(2)\n    a.Some{ sum = sum + it }\n    b ?int := None\n    b.Some{ sum = sum + 100 }\n    sum\n}",
        Value::Int(2),
    );
}

#[test]
fn several_variants_that_remain_keep_the_enum() {
    returns(
        &token(
            "kind(t Token) int => match t {\n    .Ident(_) => 1,\n    .Keyword(_) => 2,\n    .Space => 3,\n    .Comment => 4,\n}\n\
             g(t Token) int => kind(t.Comment{ .Space })\n\
             f() int => g(Token.Comment) * 10 + g(Token.Ident(9))",
        ),
        Value::Int(31),
    );
}

#[test]
fn a_chain_sees_through_a_reference() {
    returns(
        "g(o &?int) int => o.Some{ *it }.else{ 0 }\n\
         f() int {\n    a := Some(4)\n    g(&a) * 10 + g(&a)\n}",
        Value::Int(44),
    );
}

#[test]
fn a_return_in_a_block_leaves_the_function() {
    returns(
        "g(o ?int) int {\n    x := o.Some{it}.else{ return -1 }\n    x * 2\n}\n\
         f() int => g(Some(4)) * 10 + g(None)",
        Value::Int(79),
    );
}

#[test]
fn a_block_of_a_remaining_payload_has_its_type() {
    assert_faults(
        "f(o ?int) int => o.None{\"zero\"}",
        &[TypeFaultTag::MismatchedTypes],
    );
}

#[test]
fn a_statement_chain_gives_nothing() {
    assert_faults("f(o ?int) { o.Some{it} }", &[TypeFaultTag::MismatchedTypes]);
}

#[test]
fn a_chain_keeping_the_enum_does_not_change_its_arguments() {
    assert_faults(
        "enum E<T> (A(T), B, C)\nf(e E<int>) E<int> => e.B{ E.A(true) }",
        &[TypeFaultTag::MismatchedTypes],
    );
}

#[test]
fn a_variant_the_enum_does_not_have_is_unknown_in_a_chain() {
    assert_faults(
        "f(o ??int) ?int => o.None{ return None }.Err{ return None }",
        &[TypeFaultTag::UnknownChainVariant],
    );
}

#[test]
fn parentheses_end_a_chain() {
    returns(
        "g(o ??int) int => (o.None{ return -1 }).None{ return -2 }\n\
         f() int => g(Some(Some(3))) * 100 + g(Some(None)) * 10 + g(None)",
        Value::Int(279),
    );
}

#[test]
fn a_variant_is_named_once_in_a_chain() {
    assert_faults(
        "f(r Res<int, int>) int => r.Err{0}.Err{1}",
        &[TypeFaultTag::DuplicateChainVariant],
    );
}

#[test]
fn a_function_is_applied_to_the_payload() {
    returns(
        "double(x int) int => x * 2\ng(o ?int) int => o.Some{double}.else{ 0 }\n\
         f() int => g(Some(4)) * 10 + g(None)",
        Value::Int(80),
    );
    returns(
        "struct P(v int)\nP::{\n    make(v int) P => P(v: v + 1)\n}\n\
         f() int => Some(4).Some{P.make}.None{ return 0 }.v",
        Value::Int(5),
    );
}

#[test]
fn a_function_for_a_variant_without_payload_takes_nothing() {
    returns(
        "seven() int => 7\nf() int {\n    o ?int := None\n    o.Some{it}.None{seven}\n}",
        Value::Int(7),
    );
}

#[test]
fn panic_is_applied_like_any_function() {
    returns(
        "f() int {\n    r Res<int, int> := Ok(3)\n    r.Ok{it}.Err{panic}\n}",
        Value::Int(3),
    );
}

#[test]
fn a_value_named_in_a_block_is_that_value() {
    returns(
        "f() int {\n    fallback := 9\n    o ?int := None\n    o.None{fallback}\n}",
        Value::Int(9),
    );
}

#[test]
fn a_function_has_to_take_the_payload() {
    assert_faults(
        "two(a int, b int) int => a + b\nf(o ?int) int => o.Some{two}.else{ 0 }",
        &[TypeFaultTag::WrongShorthandArity],
    );
}

#[test]
fn a_map_changes_the_payload_of_one_variant() {
    returns(
        "g(r Res<int, int>) Res<int, bool> => r->Err{ x => x > 0 }\n\
         h(r Res<int, bool>) int => match r {\n    .Ok(v) => v,\n    .Err(true) => 1,\n    .Err(false) => 2,\n}\n\
         f() int => h(g(Ok(7))) * 100 + h(g(Err(5))) * 10 + h(g(Err(-5)))",
        Value::Int(712),
    );
}

#[test]
fn a_chain_after_a_map_is_on_the_mapped_value() {
    returns(
        "double(x int) int => x * 2\n\
         g(o ?int) int => o->Some{double}.None{0}\n\
         f() int => g(Some(4)) * 10 + g(None)",
        Value::Int(80),
    );
}

#[test]
fn a_map_of_an_enum_without_parameters_keeps_the_type_of_the_payload() {
    returns(
        &token(
            "g(t Token) int => match (t->Ident{ it + 1 }) {\n    .Ident(n) => n,\n    .Keyword(n) => n,\n    .Space => 0,\n    .Comment => 0,\n}\n\
             f() int => g(Token.Ident(4)) * 10 + g(Token.Keyword(3))",
        ),
        Value::Int(53),
    );
    assert_faults(
        &token("g(t Token) Token => t->Ident{ true }"),
        &[TypeFaultTag::MismatchedTypes],
    );
}

#[test]
fn a_map_names_a_variant_of_the_enum() {
    assert_faults(
        "f(o ?int) ?int => o->Ok{it}",
        &[TypeFaultTag::UnknownChainVariant],
    );
}

#[test]
fn a_panic_applied_to_the_payload_ends_the_run() {
    assert_run(
        "f() int {\n    r Res<int, int> := Err(3)\n    r.Ok{it}.Err{panic}\n}",
        Err(RunError::Panicked),
    );
}
