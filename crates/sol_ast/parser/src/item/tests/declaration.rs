use crate::FaultTag;
use crate::item::declaration::*;
use crate::support::Abort;
use crate::tests::{Run, run, word_after_visibility};

struct Outcome {
    shown: Vec<String>,
    failed: bool,
    faults: Vec<FaultTag>,
    left: String,
}

/// Parses the declaration the source starts with (`struct`, `union` or `enum`, after optional `pub`).
fn parse(source: &str) -> Outcome {
    let Run {
        result,
        faults,
        left,
    } = run(source, |parser| {
        let mut declare = vec![];
        // each entry point is called at its own keyword, as the real dispatcher does
        match word_after_visibility(source) {
            "struct" => struct_declaration(parser, &mut declare),
            "union" => union_declaration(parser, &mut declare),
            "type" => type_declaration(parser, &mut declare),
            "trait" => trait_declaration(parser, &mut declare),
            "enum" => enum_declaration(parser, &mut declare),
            _ => Err(Abort),
        }
        .map(|_| {
            declare
                .iter()
                .map(|id| parser.show_statement(*id))
                .collect::<Vec<_>>()
        })
    });
    Outcome {
        failed: result.is_err(),
        shown: result.unwrap_or_default(),
        faults: faults.iter().map(|fault| fault.kind.tag()).collect(),
        left,
    }
}

fn ok(source: &str) -> Vec<String> {
    let outcome = parse(source);
    assert!(
        !outcome.failed && outcome.faults.is_empty(),
        "{source}: {:?}",
        outcome.faults
    );
    assert_eq!(outcome.left, "", "{source}");
    outcome.shown
}

fn fails(source: &str, kind: FaultTag) {
    let outcome = parse(source);
    assert!(outcome.failed, "{source}: {:?}", outcome.shown);
    assert!(
        outcome.faults.contains(&kind),
        "{source}: {:?}",
        outcome.faults
    );
}

#[test]
fn structs() {
    assert_eq!(ok("struct S()"), ["(struct S )"]);
    assert_eq!(ok("struct S(a int)"), ["(struct S a:int)"]);
    assert_eq!(ok("struct S(a int, b str)"), ["(struct S a:int b:str)"]);
    assert_eq!(ok("struct S(a int, b str,)"), ["(struct S a:int b:str)"]);
    assert_eq!(ok("pub struct S(a int)"), ["(struct pub S a:int)"]);
    assert_eq!(
        ok("pub(crate) struct S(a int)"),
        ["(struct pub(crate) S a:int)"]
    );
    assert_eq!(
        ok("struct S(\n a int,\n b str,\n)"),
        ["(struct S a:int b:str)"]
    );
    assert_eq!(
        ok("struct S(a List<int>, b &str, c (int, int))"),
        ["(struct S a:List<int> b:&str c:(int,int))"]
    );
}

#[test]
fn struct_fields() {
    assert_eq!(
        ok("struct Data(\n text str,\n mut(crate) value int = 1,\n pub condition bool = true,\n)"),
        ["(struct Data text:str mut(crate) value:int=1 pub condition:bool=true)"]
    );
    assert_eq!(ok("struct S(pub a int)"), ["(struct S pub a:int)"]);
    assert_eq!(
        ok("struct S(pub(crate) a int)"),
        ["(struct S pub(crate) a:int)"]
    );
    assert_eq!(
        ok("struct S(mut(this) a int)"),
        ["(struct S mut(this) a:int)"]
    );
    assert_eq!(
        ok("struct S(pub(crate) mut(this) a int)"),
        ["(struct S pub(crate) mut(this) a:int)"]
    );
    assert_eq!(ok("struct S(a int = 1 + 2)"), ["(struct S a:int=(+ 1 2))"]);
}

#[test]
fn struct_generics() {
    assert_eq!(ok("struct S<T>(a T)"), ["(struct S<T> a:T)"]);
    assert_eq!(
        ok("struct S<T, U: Clone + Debug>(a T, b U)"),
        ["(struct S<T,U:Clone+Debug> a:T b:U)"]
    );
}

#[test]
fn struct_methods() {
    let shown =
        ok("struct Data(value int)::{\n value(&this) int => 1\n set(&mut this, v int) { }\n}");
    assert_eq!(shown.len(), 3);
    assert_eq!(shown[0], "(struct Data value:int)");
    assert_eq!(shown[1], "(fn mut Data::value(&this) int {(expr 1)})");
    assert_eq!(shown[2], "(fn mut Data::set(&mut this, v:int) none {})");

    // the methods of a generic struct belong to `Name<T>`
    let shown = ok("struct List<T>(a T)::{ first(&this) T => 1 }");
    assert_eq!(shown[1], "(fn mut List<T>::first(&this) T {(expr 1)})");

    let shown = ok("struct S(a int)::{ }");
    assert_eq!(shown.len(), 1);
}

#[test]
fn struct_errors() {
    fails("struct", FaultTag::ExpectedIdent);
    fails("struct S", FaultTag::ExpectedExactToken);
    fails("struct (a int)", FaultTag::ExpectedIdent);
    fails("struct S(a int", FaultTag::ExpectedExactToken);
    fails("struct S<>(a int)", FaultTag::EmptyGenericParameters);
    fails("struct S(a int)::", FaultTag::ExpectedExactToken);
    fails("struct S(a int) b", FaultTag::ExpectedStatementEnd);
}

#[test]
fn struct_field_errors_skip_the_field_only() {
    let outcome = parse("struct S(a, b int, c str)");
    assert_eq!(outcome.shown, ["(struct S b:int c:str)"]);
    assert_eq!(
        outcome.faults,
        [FaultTag::ExpectedType],
        "{:?}",
        outcome.faults
    );

    let outcome = parse("struct S(mut a int, b int)");
    assert_eq!(outcome.shown, ["(struct S b:int)"]);
    assert_eq!(outcome.faults, [FaultTag::ExpectedWriteVisibility]);
    assert!(outcome.faults[0] == FaultTag::ExpectedWriteVisibility);
}

#[test]
fn a_newline_before_the_closer_needs_a_trailing_comma() {
    let outcome = parse("struct S(a int\n)");
    assert_eq!(
        outcome.faults,
        [FaultTag::NewlineBeforeCloser],
        "{:?}",
        outcome.faults
    );
    assert_eq!(outcome.shown, ["(struct S a:int)"]);
}

#[test]
fn unions() {
    assert_eq!(
        ok("union Shape(Empty, Circle(int,), Rect{w int, h int,})"),
        ["(union Shape Empty Circle(int) Rect{w:int,h:int})"]
    );
    assert_eq!(
        ok("union Shape(Empty, Circle(int), Rect{w int, h int})"),
        ["(union Shape Empty Circle(int) Rect{w:int,h:int})"]
    );
    assert_eq!(
        ok("union Shape(\n Circle(int),\n Rect{\n w int,\n h int,\n },\n)"),
        ["(union Shape Circle(int) Rect{w:int,h:int})"]
    );
    assert_eq!(ok("pub union U(A)"), ["(union pub U A)"]);
    assert_eq!(ok("union U()"), ["(union U )"]);
    assert_eq!(
        ok("union U(A(int, str), B())"),
        ["(union U A(int,str) B())"]
    );
    assert_eq!(
        ok("union Option(None, Some(List<int>))"),
        ["(union Option None Some(List<int>))"]
    );
}

#[test]
fn union_methods() {
    let shown = ok("union Shape(Empty, Circle(int))::{\n area(&this) int => 0\n}");
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[1], "(fn mut Shape::area(&this) int {(expr 0)})");
}

#[test]
fn union_errors() {
    // the example of the grammar: newline before `)` without a trailing comma
    let outcome = parse("union Shape(Circle(int\n))");
    assert_eq!(outcome.faults, [FaultTag::NewlineBeforeCloser]);
    fails("union", FaultTag::ExpectedIdent);
    fails("union U", FaultTag::ExpectedExactToken);
    fails("union U(A", FaultTag::ExpectedExactToken);
    fails("union U(A(int)", FaultTag::ExpectedExactToken);
}

#[test]
fn a_bad_variant_is_skipped_and_the_rest_kept() {
    let outcome = parse("union U(A, 1, B(int))");
    assert_eq!(outcome.shown, ["(union U A B(int))"]);
    assert_eq!(
        outcome.faults,
        [FaultTag::ExpectedIdent],
        "{:?}",
        outcome.faults
    );

    // the broken field is skipped, the variant keeps the rest
    let outcome = parse("union U(R{a}, C)");
    assert_eq!(outcome.shown, ["(union U R{} C)"]);
    assert_eq!(outcome.faults, [FaultTag::ExpectedType]);

    // an unclosed variant ends at the enclosing `)`: the variant is dropped, the union survives
    let outcome = parse("union U(R{w int)");
    assert_eq!(outcome.shown, ["(union U )"]);
    assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken]);

    // a broken method is skipped, the struct and the other methods survive
    let outcome = parse("struct S(a int)::{ f( }");
    assert_eq!(outcome.shown, ["(struct S a:int)"]);
    assert_eq!(outcome.faults, [FaultTag::ExpectedExactToken]);
}

#[test]
fn enums() {
    assert_eq!(
        ok("enum Color(Red, Green, Blue)"),
        ["(enum Color Red Green Blue)"]
    );
    assert_eq!(
        ok("enum Color as u8 (Red = 1, Green, Blue = 4)"),
        ["(enum Color as u8 Red=1 Green Blue=4)"]
    );
    assert_eq!(ok("pub enum E(A,)"), ["(enum pub E A)"]);
    assert_eq!(ok("enum E()"), ["(enum E )"]);
    assert_eq!(ok("enum E(\n A = 1,\n B = 2,\n)"), ["(enum E A=1 B=2)"]);
    assert_eq!(
        ok("enum E as i32 (A = 1 + 2)"),
        ["(enum E as i32 A=(+ 1 2))"]
    );
    assert_eq!(ok("enum E as i32 (A = -1)"), ["(enum E as i32 A=-1)"]);
}

#[test]
fn enum_methods() {
    let shown = ok("enum Color(Red, Green)::{\n name(&this) str => 1\n}");
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[1], "(fn mut Color::name(&this) str {(expr 1)})");
}

#[test]
fn enum_errors() {
    fails("enum", FaultTag::ExpectedIdent);
    fails("enum E", FaultTag::ExpectedExactToken);
    fails("enum E as", FaultTag::ExpectedType);
    fails("enum E as u8", FaultTag::ExpectedExactToken);
    fails("enum E(A", FaultTag::ExpectedExactToken);
    let outcome = parse("enum E(A = , B)");
    assert_eq!(outcome.shown, ["(enum E B)"]);
    assert_eq!(
        outcome.faults,
        [FaultTag::ExpectedExactToken],
        "{:?}",
        outcome.faults
    );
}

#[test]
fn traits() {
    assert_eq!(ok("trait T {}"), ["(trait T [])"]);
    assert_eq!(ok("trait T { }"), ["(trait T [])"]);
    assert_eq!(ok("pub trait T { }"), ["(trait pub T [])"]);
    assert_eq!(
        ok("trait Shape {\n area(&this) int\n name(&this) str\n}"),
        ["(trait Shape [area(&this) int; name(&this) str])"]
    );
    assert_eq!(
        ok("trait T { make() T; clone(&this) T }"),
        ["(trait T [make() T; clone(&this) T])"]
    );
    assert_eq!(
        ok("trait T { scale(&this, by int, other int = 2) int }"),
        ["(trait T [scale(&this, by:int, other:int) int])"]
    );
}

#[test]
fn trait_methods_can_have_default_bodies() {
    assert_eq!(
        ok("trait T {\n area(&this) int => 0\n name(&this) str { 1 }\n kind(&this) int\n}"),
        ["(trait T [area(&this) int {(expr 0)}; name(&this) str {(expr 1)}; kind(&this) int])"]
    );
}

#[test]
fn trait_methods_can_be_generic() {
    assert_eq!(
        ok("trait T { map<U>(&this, f U) U }"),
        ["(trait T [map(&this, f:U) U])"]
    );
    assert_eq!(
        ok("trait T { map<U>(&this, f U) U where U: Clone }"),
        ["(trait T [map(&this, f:U) U])"]
    );
}

#[test]
fn trait_errors() {
    fails("trait", FaultTag::ExpectedIdent);
    fails("trait T", FaultTag::ExpectedExactToken);
    fails("trait T {", FaultTag::ExpectedExactToken);
    fails("trait T { a(&this) int", FaultTag::ExpectedExactToken);
    fails("trait T { } x", FaultTag::ExpectedStatementEnd);
    fails("trait { }", FaultTag::ExpectedIdent);
}

#[test]
fn a_bad_trait_method_is_skipped_and_the_rest_kept() {
    let outcome = parse("trait T {\n a(&this) int\n 1 + 2\n b(&this) int\n}");
    assert_eq!(outcome.shown, ["(trait T [a(&this) int; b(&this) int])"]);
    assert_eq!(
        outcome.faults,
        [FaultTag::ExpectedIdent],
        "{:?}",
        outcome.faults
    );
    assert_eq!(outcome.left, "");

    // two signatures on one line need a `;`
    let outcome = parse("trait T { a(&this) int b(&this) int }");
    assert_eq!(
        outcome.faults,
        [FaultTag::ExpectedStatementEnd],
        "{:?}",
        outcome.faults
    );
}

#[test]
fn every_prefix_terminates() {
    let sources = [
        "pub(crate) struct Data<T: A>(\n text str,\n pub mut(crate) value int = 1,\n)::{ value(&this) int => 1 }\n",
        "pub union Shape(Empty, Circle(int,), Rect{w int, h int,})::{ area(&this) => 1 }\n",
        "pub enum Color as u8 (Red = 1, Green)::{ name(&this) => 1 }\n",
        "pub trait Shape {\n area(&this) int => 0\n name<T>(&this, a T) str where T: A\n}\n",
    ];
    for source in sources {
        for end in 0..=source.len() {
            let _ = parse(&source[..end]);
        }
    }
}

#[test]
fn type_declarations() {
    assert_eq!(ok("type Id := uint"), ["(type Id uint)"]);
    assert_eq!(
        ok("pub type Meters := distinct f64"),
        ["(type pub Meters distinct f64)"]
    );
    assert_eq!(
        ok("type Percent := u8 limit 0..=100"),
        ["(type Percent u8 limit (..= 0 100))"]
    );
    assert_eq!(
        ok("type Level := distinct u8 limit 1..=5"),
        ["(type Level distinct u8 limit (..= 1 5))"]
    );
    assert_eq!(
        ok("type MolRes<T> := Res<T, MolFault>"),
        ["(type MolRes Res<T,MolFault>)"]
    );
}

#[test]
fn type_declarations_fail() {
    fails("type Id uint", FaultTag::ExpectedExactToken);
    fails("type := uint", FaultTag::ExpectedIdent);
}

#[test]
fn a_trait_method_can_bound_this() {
    assert_eq!(
        ok("trait T { take(this) where This: Sized }"),
        ["(trait T [take(this) none])"]
    );
    assert_eq!(
        ok("trait T { map<U>(this, f U) U where This: Sized, U: Clone }"),
        ["(trait T [map(this, f:U) U])"]
    );
}
