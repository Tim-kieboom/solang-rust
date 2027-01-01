//! Enums (GRAMMAR 2.7, 5.6, 5.11): variants with and without payloads, `match` on them, `is`, `?T` as the
//! `Option` it is, and `?`.

use faults::Faultable;
use interpreter::Value;
use typeck::TypeFaultTag;
use vocab::PointerWidth;

use super::{
    interpreter::returns, layout as layouts, printing::prints, typeck_items::typed_bodies,
};
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

/// The tags of every fault of `source`.
fn faults(source: &str) -> Vec<TypeFaultTag> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiled");
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect()
}

#[track_caller]
pub(super) fn assert_faults(source: &str, expected: &[TypeFaultTag]) {
    let (text, _) = typed_bodies(source);
    assert_eq!(faults(source), expected, "{source}\n{text}");
}

const SHAPE: &str = "enum Shape (Empty, Circle(int), Rect(w int, h int))\n\
    area(shape Shape) int => match shape {\n\
        .Empty => 0,\n\
        .Circle(r) => r * r * 3,\n\
        .Rect(w:, h:) if w == h => w * w,\n\
        Shape.Rect(w:, h: tall) => w * tall,\n\
    }\n";

fn shape(rest: &str) -> String {
    format!("{SHAPE}{rest}")
}

#[test]
fn a_variant_is_made_and_matched() {
    returns(
        &shape(
            "f() int => area(Shape.Empty) + area(Shape.Circle(2)) * 100 + area(Shape.Rect(w: 2, h: 3)) * 10000 + area(Shape.Rect(h: 4, w: 4))",
        ),
        Value::Int(61216),
    );
}

#[test]
fn a_match_sees_through_a_reference() {
    returns(
        &shape(
            "side(shape &Shape) int => match shape {\n    .Rect(w:, ..) => *w,\n    .Circle(r) => *r,\n    .Empty => -1,\n}\n\
             f() int {\n    s := Shape.Rect(w: 5, h: 6)\n    side(&s) + side(&Shape.Empty)\n}",
        ),
        Value::Int(4),
    );
}

#[test]
fn patterns_nest() {
    returns(
        "enum Inner (A(bool), B)\nenum Outer (One(Inner), Two)\n\
         g(o Outer) int => match o {\n    .One(.A(true)) => 1,\n    .One(.A(false)) => 2,\n    .One(.B) => 3,\n    .Two => 4,\n}\n\
         f() int => g(Outer.One(Inner.A(true))) + g(Outer.One(Inner.A(false))) * 10 + g(Outer.One(Inner.B)) * 100 + g(Outer.Two) * 1000",
        Value::Int(4321),
    );
}

#[test]
fn an_enum_can_be_generic() {
    returns(
        "enum Maybe<T> (Yes(T), No)\n\
         or<T>(m Maybe<T>, other T) T => match m {\n    .Yes(v) => v,\n    .No => other,\n}\n\
         f() int => or(Maybe.Yes(3), 9) + if or(Maybe.No, true) { 10 } else { 0 }",
        Value::Int(13),
    );
}

#[test]
fn an_optional_type_is_the_option_of_the_prelude() {
    returns(
        "half(n int) ?int => if n % 2 == 0 { Some(n / 2) } else { None }\n\
         or(m ?int, other int) int => match m {\n    Some(v) => v,\n    None => other,\n}\n\
         f() int => or(half(8), 100) + or(half(3), 100)",
        Value::Int(104),
    );
}

#[test]
fn is_tests_a_pattern_and_binds_its_names() {
    returns(
        &shape(
            "g(s Shape) int {\n    if s is .Circle(r) { return r }\n    if s is not .Empty { return 100 }\n    0\n}\n\
             f() int => g(Shape.Circle(7)) + g(Shape.Rect(w: 1, h: 1)) + g(Shape.Empty)",
        ),
        Value::Int(107),
    );
}

#[test]
fn a_method_of_a_trait_can_be_implemented_for_an_enum() {
    returns(
        "enum Coin (Head, Tail)\ntrait Worth {\n    worth(&this) int\n}\n\
         Coin::impl Worth worth(&this) int => match this {\n    .Head => 1,\n    .Tail => 2,\n}\n\
         f() int => Coin.Head.worth() + Coin.Tail.worth() * 10",
        Value::Int(21),
    );
}

#[test]
fn question_returns_early_with_the_exit_of_the_function() {
    returns(
        "half(n int) ?int => if n % 2 == 0 { Some(n / 2) } else { None }\n\
         quarter(n int) ?int => Some(half(half(n)?)?)\n\
         or(m ?int, other int) int => match m {\n    Some(v) => v,\n    None => other,\n}\n\
         f() int => or(quarter(12), 100) * 1000 + or(quarter(6), 100)",
        Value::Int(3100),
    );
    returns(
        "check(n int) Res<int, bool> => if n > 0 { Ok(n) } else { Err(true) }\n\
         twice(n int) Res<int, bool> {\n    v := check(n)?\n    Ok(v * 2)\n}\n\
         get(r Res<int, bool>) int => match r {\n    Ok(v) => v,\n    Err(_) => -1,\n}\n\
         f() int => get(twice(21)) * 100 + get(twice(0))",
        Value::Int(4199),
    );
}

#[test]
fn a_match_names_every_variant() {
    assert_faults(
        &shape("g(s Shape) int => match s {\n    .Empty => 0,\n    .Circle(_) => 1,\n}"),
        &[TypeFaultTag::NonExhaustiveMatch],
    );
    assert_faults(
        "enum E (A(bool), B)\ng(e E) int => match e {\n    .A(true) => 0,\n    .B => 1,\n}",
        &[TypeFaultTag::NonExhaustiveMatch],
    );
}

#[test]
fn what_is_wrong_with_a_variant_is_a_fault() {
    assert_faults(
        &shape("g() { s := Shape.Square }"),
        &[TypeFaultTag::UnknownItem],
    );
    assert_faults(
        &shape("g() { s := Shape.Rect(w: 1) }"),
        &[TypeFaultTag::MissingArgument],
    );
    assert_faults(
        &shape("g(s Shape) { if s is .Rect(a, b) {} }"),
        &[
            TypeFaultTag::PositionalNamedField,
            TypeFaultTag::PositionalNamedField,
        ],
    );
    assert_faults(
        &shape("g(s Shape) { if s is not .Circle(r) {} }"),
        &[TypeFaultTag::BindingInNegatedPattern],
    );
}

#[test]
fn question_needs_an_exit_that_the_function_has_too() {
    assert_faults(
        "enum E (A, B)\ng(e E) ?int {\n    e?\n    None\n}",
        &[TypeFaultTag::NotTryType],
    );
    assert_faults("g(m ?int) int => m?", &[TypeFaultTag::QuestionMismatch]);
    assert_faults(
        "g(m ?int) Res<int, bool> => Ok(m?)",
        &[TypeFaultTag::QuestionMismatch],
    );
}

#[test]
fn an_enum_that_holds_itself_by_value_has_no_size() {
    let source = "enum List (End, More(int, List))\nmake() List => List.End\npub main() {\n    x := make()\n}";
    assert_eq!(
        layouts::faults(PointerWidth::Bits64, source),
        [::layout::LayoutFaultTag::InfiniteSize]
    );
}

#[test]
fn an_enum_and_its_values_print_in_sol_syntax() {
    let (text, tags) = typed_bodies(
        "enum Shape (Empty, Circle(int), Rect(w int, h int))\n\
         f(s Shape) bool {\n    a := Shape.Rect(h: 2, w: 1)\n    b := Shape.Circle(3)\n    s is .Rect(h:, ..)\n}",
    );
    assert!(tags.is_empty(), "{tags:?}\n{text}");
    assert_eq!(
        text,
        "f() {\n    a Shape := Shape.Rect(h: 2int, w: 1int)\n    b Shape := Shape.Circle(3int)\n    s is .Rect(1: h)\n}\n"
    );
}

#[test]
fn is_binds_in_a_loop_and_next_to_a_condition() {
    returns(
        "enum One (Only(int))\n\
         next(n int) ?int => if n > 0 { Some(n) } else { None }\n\
         f() int {\n    mut n := 4\n    mut sum := 0\n    for next(n) is Some(v) {\n        sum += v\n        n -= 1\n    }\n    o := One.Only(5)\n    if o is .Only(x) && x > 4 { sum += x * 100 }\n    sum\n}",
        Value::Int(510),
    );
}

#[test]
fn or_patterns_take_several_variants() {
    returns(
        &shape(
            "g(s Shape) int => match s {\n    .Empty | .Circle(_) => 1,\n    .Rect(..) => 2,\n}\n\
             f() int => g(Shape.Empty) + g(Shape.Circle(1)) * 10 + g(Shape.Rect(w: 1, h: 2)) * 100",
        ),
        Value::Int(211),
    );
}

#[test]
fn a_dot_variant_is_a_variant_of_the_expected_enum() {
    returns(
        &shape(
            "square() Shape => .Rect(w: 3, h: 3)\n\
             pick(n int) Shape {\n    if n == 0 { return .Empty }\n    if n == 1 {\n        .Circle(1)\n    } else { square() }\n}\n\
             f() int {\n    mut s Shape := .Circle(2)\n    a := area(s)\n    s = .Empty\n    a + area(s) * 100 + area(.Rect(w: 1, h: 2)) * 1000 + area(pick(1)) * 10000 + area(pick(2)) * 100000 + area(pick(0))\n}",
        ),
        Value::Int(932012),
    );
}

#[test]
fn a_dot_variant_of_an_optional_type_nests_and_is_behind_a_reference() {
    returns(
        "struct Holder(value ??int)\n\
         get(m ??int) int => match m {\n    .Some(.Some(v)) => v,\n    .Some(.None) => 1,\n    .None => 2,\n}\n\
         by(m &?int) int => match m {\n    .Some(v) => *v,\n    .None => 0,\n}\n\
         empty() ?int => .None\n\
         f() int {\n    h := Holder(value: .Some(.Some(5)))\n    get(h.value) * 100 + get(.Some(.None)) * 10 + get(.None) + by(&.Some(7)) * 1000 + by(&empty())\n}",
        Value::Int(7512),
    );
}

#[test]
fn a_variant_pattern_names_the_fields_of_the_variant() {
    let rect = |fields: &str| {
        shape(&format!(
            "g(s Shape) int => match s {{ .Rect({fields}) => 1, _ => 0 }}"
        ))
    };
    assert_faults(&rect("w: _, h: _"), &[]);
    assert_faults(&rect("w: _, .."), &[]);
    assert_faults(&rect("w: _"), &[TypeFaultTag::MissingPatternField]);
    assert_faults(&rect("w: _, h: _, depth: _"), &[TypeFaultTag::UnknownItem]);
    assert_faults(
        &shape("g(s Shape) int => match s { .Circle(_, _) => 1, _ => 0 }"),
        &[TypeFaultTag::UnexpectedArgument],
    );
}

#[test]
fn a_dot_variant_needs_an_enum_that_is_expected() {
    assert_faults("g() { x := .None }", &[TypeFaultTag::CannotInfer]);
    assert_faults("g() { x int := .None }", &[TypeFaultTag::MismatchedTypes]);
    assert_faults(
        &shape("g() { s Shape := .Square }"),
        &[TypeFaultTag::UnknownItem],
    );
    assert_faults(
        &shape("g() { s Shape := .Circle() }"),
        &[TypeFaultTag::MissingArgument],
    );
}

#[test]
fn a_variant_with_a_none_payload_is_written_without_it() {
    // GRAMMAR 5.1
    returns(
        "g(ok bool) Res<none, int> => if ok { .Ok } else { .Err(7) }
f() int => match g(true) {
    .Ok(_) => 1,
    .Err(code) => code,
} * 10 + match g(false) {
    .Ok(_) => 1,
    .Err(code) => code,
}",
        Value::Int(17),
    );
}

const PAIR: &str = "enum Side (Left(int), Right(int), Neither)\n";

#[test]
fn a_name_of_an_or_pattern_is_bound_by_whichever_alternative_matches() {
    returns(
        &format!(
            "{PAIR}g(s Side) int => match s {{\n    .Left(x) | .Right(x) => x,\n    .Neither => 0,\n}}\n\
             f() int => g(Side.Left(1)) * 100 + g(Side.Right(2)) * 10 + g(Side.Neither)"
        ),
        Value::Int(120),
    );
}

#[test]
fn a_guard_sees_the_name_of_an_or_pattern() {
    returns(
        &format!(
            "{PAIR}g(s Side) int => match s {{\n    .Left(x) | .Right(x) if x > 1 => x,\n    _ => 9,\n}}\n\
             f() int => g(Side.Left(1)) * 100 + g(Side.Right(2)) * 10 + g(Side.Left(3))"
        ),
        Value::Int(923),
    );
}

#[test]
fn an_or_pattern_binds_its_name_in_is_and_below_a_variant() {
    returns(
        &format!(
            "{PAIR}enum Wrap (One(Side), None_)\n\
             g(s Side) int => if s is .Left(x) | .Right(x) {{ x }} else {{ 0 }}\n\
             h(w Wrap) int => match w {{\n    .One(.Left(x) | .Right(x)) => x,\n    _ => 0,\n}}\n\
             f() int => g(Side.Right(4)) * 10 + h(Wrap.One(Side.Right(5)))"
        ),
        Value::Int(45),
    );
}

#[test]
fn the_alternatives_of_an_or_pattern_give_a_name_one_type() {
    assert_faults(
        "enum E (A(int), B(u8))\nf(e E) int => match e {\n    .A(x) | .B(x) => 0,\n}",
        &[TypeFaultTag::MismatchedTypes],
    );
}

#[test]
fn a_variant_of_an_enum_with_text_values_is_made_and_matched() {
    returns(
        "enum Op as &str (Add = \"+\", Sub = \"-\", Mul = \"*\")\n\
         rank(op Op) int => match op { .Add | .Sub => 1, .Mul => 2 }\n\
         f() int => rank(Op.Mul) * 10 + rank(.Sub) + if Op.Add is .Add { 100 } else { 0 }",
        Value::Int(121),
    );
}

#[test]
fn an_enum_with_char_values_nests_in_a_payload() {
    returns(
        "enum Sign as char (Plus = '+', Minus = '-')\n\
         f() int => match Some(Sign.Minus) { Some(.Plus) => 1, Some(.Minus) => 2, None => 3 }",
        Value::Int(2),
    );
}

#[test]
fn every_variant_of_a_table_of_values_needs_one_of_its_own() {
    assert_faults("enum Op as &str (Add)", &[TypeFaultTag::MissingEnumValue]);
    assert_faults(
        "enum Op as &str (Add = \"+\", Plus = \"+\")",
        &[TypeFaultTag::DuplicateEnumValue],
    );
}

const OP: &str = "enum Op as &str (Add = \"+\", Minus = \"-\")\n\
    name(text &str) int => match text {\n    \"+\" => 1,\n    \"-\" => 2,\n    _ => 9,\n}\n";

#[test]
fn the_value_of_a_variant_is_a_cast_to_the_as_type() {
    returns(
        &format!(
            "{OP}f() int {{\n    op := Op.Minus\n    name(<&str>.(&op)) * 10 + name(<&str>.(Op.Add))\n}}"
        ),
        Value::Int(21),
    );
    returns(
        "enum C as char (A = 'a', B = 'b')\nf() int => match char.(C.B) {\n    'b' => 1,\n    _ => 0,\n}",
        Value::Int(1),
    );
    returns(
        "enum K as &str (Click(int) = \"click\", Key = \"key\")\n\
         f() int {\n    one := K.Click(3)\n    text := <&str>.(&one)\n    again := match one {\n        .Click(n) => n,\n        .Key => 0,\n    }\n    match text {\n        \"click\" => again,\n        _ => 0,\n    }\n}",
        Value::Int(3),
    );
}

#[test]
fn try_from_gives_the_variant_with_that_value() {
    returns(
        &format!(
            "{OP}find(text &str) int => match Op.tryFrom(text) {{\n    .Some(.Add) => 1,\n    .Some(.Minus) => 2,\n    .None => 3,\n}}\n\
                  f() int => find(\"+\") * 100 + find(\"-\") * 10 + find(\"*\")"
        ),
        Value::Int(123),
    );
    returns(
        "enum C as char (A = 'a', B = 'b')\nf() int => match C.tryFrom('b') {\n    .Some(.B) => 1,\n    _ => 0,\n}",
        Value::Int(1),
    );
}

#[test]
fn an_enum_with_a_payload_has_no_try_from() {
    assert_faults(
        "enum K as &str (Click(int) = \"click\", Key = \"key\")\nf() { found := K.tryFrom(\"key\") }",
        &[TypeFaultTag::TryFromPayloadEnum],
    );
}

#[test]
fn the_variants_are_listed_in_the_order_they_are_written() {
    prints(
        "enum Symbol as &str (Add = \"+\", Pow = \"**\")\npub main() {\n    all := Symbol.VARIANTS\n    println(all.len())\n    for symbol in Symbol.VARIANTS { println(<&str>.(symbol)) }\n    println(f\"{all[1]}\")\n}",
        "2\n+\n**\n**\n",
    );
}

#[test]
fn the_variants_of_an_enum_without_values_are_listed() {
    prints(
        "enum Side (Left, Right)\nall() &'static [..]Side => Side.VARIANTS\npub main() {\n    for side in all() {\n        match side {\n            .Left => println(\"left\"),\n            .Right => println(\"right\"),\n        }\n    }\n}",
        "left\nright\n",
    );
}

#[test]
fn an_enum_with_a_payload_has_no_variants_list() {
    assert_faults(
        "enum K (Click(int), Key)\nf() { all := K.VARIANTS }",
        &[TypeFaultTag::UnknownItem],
    );
}

/// `&T` has the `Display` and the `Debug` of `T`, and no other trait of it (GRAMMAR 5.1).
#[test]
fn a_reference_has_no_partial_eq() {
    assert_faults(
        "same<T: PartialEq>(a T, b T) {}\nf() {\n    x := 1\n    same(&x, &x)\n}",
        &[TypeFaultTag::BoundNotMet],
    );
}

/// A pattern looks through a reference that is held, as it does through one that is matched (GRAMMAR 5.6).
#[test]
fn a_pattern_looks_through_a_field_that_is_a_reference() {
    prints(
        "enum Token&(Ident(&str), Other)
kind(t Token&) &'static str => match t {
    .Ident(\"x\") => \"x\",
    .Ident(\"y\" | \"z\") => \"yz\",
    .Ident(name) => \"name\",
    .Other => \"other\",
}
pub main() {
    println(f\"{kind(.Ident(\"x\"))} {kind(.Ident(\"z\"))} {kind(.Ident(\"w\"))}\")
}",
        "x yz name\n",
    );
    prints(
        "enum Inner(A(u8), B)
struct Held&(inner &Inner)
enum Outer&(Held(&Inner), None)
read(o Outer&) u8 => match o {
    .Held(.A(0)) => 1,
    .Held(.A(n)) => *n,
    .Held(.B) => 2,
    .None => 3,
}
pub main() {
    a := Inner.A(7)
    pair := (&a, 1)
    second := match pair { (.A(n), _) => *n, (.B, _) => 0 }
    println(f\"{read(.Held(&a))} {read(.Held(&Inner.B))} {second}\")
}",
        "7 2 7\n",
    );
}

#[test]
fn a_match_through_a_reference_field_is_checked_for_what_it_leaves_out() {
    assert_faults(
        "enum Inner(A, B)\nenum Outer&(Held(&Inner))\nf(o Outer&) => match o { .Held(.A) => {} }",
        &[TypeFaultTag::NonExhaustiveMatch],
    );
}

#[test]
fn a_map_written_as_a_chain_is_reported_as_one() {
    // GRAMMAR 5.8: only `.Some` on a `?T` and `.Ok` on a `Res`, with nothing that handles the rest
    for source in [
        "f(opt ?int) { x := opt.Some{it} }",
        "f(res Res<int, bool>) { x := res.Ok{it + 1} }",
    ] {
        assert_eq!(faults(source), [TypeFaultTag::UseMapForm], "{source}");
    }
    for source in [
        "f(opt ?int) { opt.Some{ x := it } }",
        "f(opt ?int) int => opt.Some{it}.else{ 0 }",
        "f(opt ?int) int => opt.None{0}",
    ] {
        assert_eq!(faults(source), Vec::<TypeFaultTag>::new(), "{source}");
    }
    // any other variant that does not fit is a plain mismatch
    assert_eq!(
        faults("f(opt ?int) int => opt.None{\"zero\"}"),
        [TypeFaultTag::MismatchedTypes]
    );
}

#[test]
fn unreachable_takes_an_optional_message() {
    for source in ["f() int => unreachable()", "f() int => unreachable(\"no\")"] {
        assert_eq!(faults(source), Vec::<TypeFaultTag>::new(), "{source}");
    }
}

#[test]
fn an_enum_has_associated_functions_beside_its_variants() {
    returns(
        "enum B (A, C)::{\n    pub make() B => .C\n}\nf() int => match B.make() { .A => 1, .C => 2 }",
        Value::Int(2),
    );
    returns(
        "trait Made {\n    made() This\n}\nenum B (A, C)\nB::impl Made {\n    made() B => B.C\n}\nf() int => match B.made() { .A => 1, .C => 2 }",
        Value::Int(2),
    );
    // a name that is neither stays unknown
    assert_eq!(
        faults("enum B (A, C)\nf() { x := B.make() }"),
        [TypeFaultTag::UnknownItem]
    );
}

#[test]
fn question_converts_the_error_with_the_cast_of_the_returned_one() {
    // GRAMMAR 5.15: the payload goes through the cast, which `#[from]` or a written one gives
    let low = "enum Low(Broken(int))\nfail() Res<none, Low> => .Err(.Broken(7))\n";
    let read = "f() int => match g() {\n    .Ok => 0,\n    .Err(.Wrapped(.Broken(n))) => n,\n    .Err(.Other) => 1,\n}";
    returns(
        &format!(
            "{low}enum High(Wrapped(#[from] Low), Other)\ng() Res<none, High> {{\n    fail()?\n    Ok\n}}\n{read}"
        ),
        Value::Int(7),
    );
    returns(
        &format!(
            "{low}enum High(Wrapped(Low), Other)::{{\n    This.(low Low) => .Wrapped(low)\n}}\ng() Res<none, High> {{\n    fail()?\n    Ok\n}}\n{read}"
        ),
        Value::Int(7),
    );
    assert_eq!(
        faults(&format!(
            "{low}enum High(Wrapped(Low), Other)\ng() Res<none, High> {{\n    fail()?\n    Ok\n}}"
        )),
        [TypeFaultTag::MismatchedTypes]
    );
}
