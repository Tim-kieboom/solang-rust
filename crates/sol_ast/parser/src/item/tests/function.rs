use crate::FaultTag;
use crate::item::function::*;
use crate::tests::{Run, run};
use crate::{AbortResult, HasCursor};
use ast::{ParameterThis, StatementId, ThisType, Visibility};
use faults::FaultMode;

struct Outcome {
    shown: String,
    faults: Vec<(FaultMode, FaultTag)>,
    left: String,
}

fn outcome(
    source: &str,
    parse: impl FnOnce(&mut crate::tests::Host) -> AbortResult<Vec<StatementId>>,
) -> Outcome {
    let Run {
        result,
        faults,
        left,
    } = run(source, |parser| {
        parse(parser).map(|ids| {
            ids.iter()
                .map(|id| parser.show_statement(*id))
                .collect::<Vec<_>>()
                .join(" | ")
        })
    });
    Outcome {
        shown: result.unwrap_or_else(|_| "<abort>".to_string()),
        faults: faults
            .iter()
            .map(|fault| (fault.mode, fault.kind.tag()))
            .collect(),
        left,
    }
}

fn parse_function(source: &str) -> Outcome {
    outcome(source, |parser| {
        function(parser, FunctionScope::File).map(|id| vec![id])
    })
}

fn parse_method(source: &str) -> Outcome {
    outcome(source, |parser| method(parser).map(|id| vec![id]))
}

fn ok_function(source: &str) -> String {
    let result = parse_function(source);
    assert!(result.faults.is_empty(), "{source}: {:?}", result.faults);
    assert_eq!(result.left, "", "{source}");
    result.shown
}

fn ok_method(source: &str) -> String {
    let result = parse_method(source);
    assert!(result.faults.is_empty(), "{source}: {:?}", result.faults);
    assert_eq!(result.left, "", "{source}");
    result.shown
}

fn ok_cast(source: &str) -> String {
    let result = outcome(source, |parser| cast_definition(parser).map(|id| vec![id]));
    assert!(result.faults.is_empty(), "{source}: {:?}", result.faults);
    assert_eq!(result.left, "", "{source}");
    result.shown
}

fn fails_function(source: &str, kind: FaultTag) {
    let result = parse_function(source);
    assert_eq!(result.shown, "<abort>", "{source}");
    assert_eq!(result.faults.len(), 1, "{source}: {:?}", result.faults);
    assert!(result.faults[0].1 == kind, "{source}: {:?}", result.faults);
}

#[test]
fn plain_functions() {
    assert_eq!(
        ok_function("add(a int, b int) int { a + b }"),
        "(fn mut add(a:int, b:int) int {(expr (+ a b))})"
    );
    assert_eq!(
        ok_function("add(a int, b int) int => a + b"),
        "(fn mut add(a:int, b:int) int {(expr (+ a b))})"
    );
    assert_eq!(ok_function("add() {}"), "(fn mut add() none {})");
    assert_eq!(ok_function("add() => 1"), "(fn mut add() none {(expr 1)})");
    assert_eq!(
        ok_function("add(a int,) => 1"),
        "(fn mut add(a:int) none {(expr 1)})"
    );
    assert_eq!(
        ok_function("add(\n a int,\n b &mut int,\n) int => a"),
        "(fn mut add(a:int, b:&mut int) int {(expr a)})"
    );
}

#[test]
fn visibility_and_modifiers() {
    assert_eq!(
        ok_function("const add(a int) int => a"),
        "(fn const add(a:int) int {(expr a)})"
    );
    assert_eq!(ok_function("pub add() {}"), "(fn pub mut add() none {})");
    assert_eq!(
        ok_function("pub(crate) add() {}"),
        "(fn pub(crate) mut add() none {})"
    );
    assert_eq!(
        ok_function("pub(this) add() {}"),
        "(fn pub(this) mut add() none {})"
    );
    assert_eq!(
        ok_function("pub(this) const add(a int) int => a"),
        "(fn pub(this) const add(a:int) int {(expr a)})"
    );
    assert_eq!(
        ok_function("pub(crate) const add(a int, b int) int => a + b"),
        "(fn pub(crate) const add(a:int, b:int) int {(expr (+ a b))})"
    );
}

#[test]
fn mut_on_a_function_is_a_fault() {
    // O118: the function modifiers are `const` and `unsafe`; the function itself still parses
    let result = parse_function("mut add(a int) int => a");
    assert_eq!(result.shown, "(fn mut add(a:int) int {(expr a)})");
    assert_eq!(result.faults, [(FaultMode::Error, FaultTag::MutOnFunction)]);
    assert_eq!(result.faults[0].0, FaultMode::Error);
    assert_eq!(result.left, "");
}

#[test]
fn generics_and_bounds() {
    assert_eq!(
        ok_function("add<T>(a T) T => a"),
        "(fn mut add<T>(a:T) T {(expr a)})"
    );
    assert_eq!(
        ok_function("add<T, U>(a T, b U) => a"),
        "(fn mut add<T,U>(a:T, b:U) none {(expr a)})"
    );
    assert_eq!(
        ok_function("add<T: Display + Clone>(a T) T => a"),
        "(fn mut add<T:Display+Clone>(a:T) T {(expr a)})"
    );
    assert_eq!(
        ok_function("add<T: List<int>>(a T) => a"),
        "(fn mut add<T:List<int>>(a:T) none {(expr a)})"
    );
}

#[test]
fn a_free_function_has_no_this_to_bound() {
    fails_function(
        "make() where This: Sized {}",
        FaultTag::UnknownGenericParameter,
    );
}

#[test]
fn where_clauses_add_bounds_to_the_generic() {
    assert_eq!(
        ok_function("add<T>(a T) T where T: Display => a"),
        "(fn mut add<T:Display>(a:T) T {(expr a)})"
    );
    assert_eq!(
        ok_function("add<T: Clone>(a T) T where T: Display + Debug { a }"),
        "(fn mut add<T:Clone+Display+Debug>(a:T) T {(expr a)})"
    );
    assert_eq!(
        ok_function("add<T, U>(a T, b U) where T: A, U: B { }"),
        "(fn mut add<T:A,U:B>(a:T, b:U) none {})"
    );
    assert_eq!(
        ok_function("add<T>(a T) where T: A, { }"),
        "(fn mut add<T:A>(a:T) none {})"
    );
    fails_function(
        "add<T>(a T) where U: Display => a",
        FaultTag::UnknownGenericParameter,
    );
    fails_function(
        "add(a int) where T: Display => a",
        FaultTag::UnknownGenericParameter,
    );
}

#[test]
fn optional_parameters() {
    assert_eq!(
        ok_function("greet(name str, loud bool = false) { }"),
        "(fn mut greet(name:str, loud:bool=false) none {})"
    );
    assert_eq!(
        ok_function("scale(v int, by int = 2) int => v * by"),
        "(fn mut scale(v:int, by:int=2) int {(expr (* v by))})"
    );

    // the bad parameter is skipped and reported, the function itself still parses
    let result = parse_function("add(a int, b int = 1, c int) int => a");
    assert_eq!(result.shown, "(fn mut add(a:int, b:int=1) int {(expr a)})");
    assert_eq!(
        result.faults,
        [(FaultMode::Error, FaultTag::RequiredAfterOptionalParameter)]
    );
    assert!(result.faults[0].1 == FaultTag::RequiredAfterOptionalParameter);
}

#[test]
fn function_errors() {
    fails_function("add(a int) int", FaultTag::ExpectedFunctionBody);
    fails_function("add a int => 1", FaultTag::ExpectedExactToken);
    fails_function("add(a int", FaultTag::ExpectedExactToken);
    fails_function("add<>(a int) => 1", FaultTag::EmptyGenericParameters);
}

#[test]
fn a_bad_parameter_is_skipped_and_the_function_still_parses() {
    // `a` and `b` have no type: two faults, the function is returned without them
    let result = parse_function("add(a, b) int => a");
    assert_eq!(result.shown, "(fn mut add() int {(expr a)})");
    assert_eq!(result.faults.len(), 2);
    assert!(
        result
            .faults
            .iter()
            .all(|(_, message)| *message == FaultTag::ExpectedType)
    );

    // `this` outside a method
    let result = parse_function("add(this, a int) => 1");
    assert_eq!(result.shown, "(fn mut add(a:int) none {(expr 1)})");
    assert_eq!(
        result.faults,
        [(FaultMode::Error, FaultTag::ThisNotFirstParameter)]
    );
    assert_eq!(result.faults[0].1, FaultTag::ThisNotFirstParameter);

    let result = parse_function("add(a int, &this) => 1");
    assert_eq!(result.shown, "(fn mut add(a:int) none {(expr 1)})");
    assert_eq!(
        result.faults,
        [(FaultMode::Error, FaultTag::ThisNotFirstParameter)]
    );
}

#[test]
fn a_return_type_must_be_on_the_same_line() {
    // the next line is the next statement, here the missing body is the fault
    fails_function("add()\nint => 1", FaultTag::ExpectedFunctionBody);
}

#[test]
fn methods() {
    assert_eq!(
        ok_method("u8::max() u8 => 255"),
        "(fn mut u8::max() u8 {(expr 255)})"
    );
    assert_eq!(
        ok_method("Data::value(&this) int => 1"),
        "(fn mut Data::value(&this) int {(expr 1)})"
    );
    assert_eq!(
        ok_method("Data::set(&mut this, v int) { }"),
        "(fn mut Data::set(&mut this, v:int) none {})"
    );
    assert_eq!(
        ok_method("Counter::consume(mut this) uint => 1"),
        "(fn mut Counter::consume(mut this) uint {(expr 1)})"
    );
    assert_eq!(
        ok_method("Data::consume(this) => 1"),
        "(fn mut Data::consume(this) none {(expr 1)})"
    );
    assert_eq!(
        ok_method("List<int>::len(&this) int => 1"),
        "(fn mut List<int>::len(&this) int {(expr 1)})"
    );
    assert_eq!(
        ok_method("pub const Data::make<T>(v T) Data => 1"),
        "(fn pub const Data::make<T>(v:T) Data {(expr 1)})"
    );
}

#[test]
fn this_must_be_the_first_parameter_of_a_method() {
    let result = parse_method("Data::f(a int, this) {}");
    assert_eq!(result.shown, "(fn mut Data::f(a:int) none {})");
    assert_eq!(
        result.faults,
        [(FaultMode::Error, FaultTag::ThisNotFirstParameter)]
    );
    assert!(result.faults[0].1 == FaultTag::ThisNotFirstParameter);
}

#[test]
fn method_blocks() {
    let result = outcome(
        "Data::{\n value(&this) int => 1\n set(&mut this, v int) { }\n}",
        |parser| {
            let mut statements = vec![];
            method_block(parser, &mut statements).map(|_| statements)
        },
    );
    assert!(result.faults.is_empty(), "{:?}", result.faults);
    assert_eq!(
        result.shown,
        "(fn mut Data::value(&this) int {(expr 1)}) | (fn mut Data::set(&mut this, v:int) none {})"
    );
    assert_eq!(result.left, "");

    let result = outcome("Data::{ a() {}; b() {} }", |parser| {
        let mut statements = vec![];
        method_block(parser, &mut statements).map(|_| statements)
    });
    assert!(result.faults.is_empty(), "{:?}", result.faults);
    assert_eq!(
        result.shown,
        "(fn mut Data::a() none {}) | (fn mut Data::b() none {})"
    );

    let result = outcome("Data::{ }", |parser| {
        let mut statements = vec![];
        method_block(parser, &mut statements).map(|_| statements)
    });
    assert!(result.faults.is_empty());
    assert_eq!(result.shown, "");

    let result = outcome("Data::{ pub const a() => 1 }", |parser| {
        let mut statements = vec![];
        method_block(parser, &mut statements).map(|_| statements)
    });
    assert_eq!(result.shown, "(fn pub const Data::a() none {(expr 1)})");
}

#[test]
fn a_bad_member_does_not_lose_the_others() {
    let result = outcome("Data::{ a() {}\n 1\n b() {} }", |parser| {
        let mut statements = vec![];
        method_block(parser, &mut statements).map(|_| statements)
    });
    assert_eq!(
        result.faults,
        [(FaultMode::Error, FaultTag::ExpectedIdent)],
        "{:?}",
        result.faults
    );
    assert_eq!(
        result.shown,
        "(fn mut Data::a() none {}) | (fn mut Data::b() none {})"
    );
    assert_eq!(result.left, "");
}

#[test]
fn casts() {
    assert_eq!(
        ok_cast("Data::This.(name str) => 1"),
        "(fn mut Data::This(name:str) Data {(expr 1)})"
    );
    assert_eq!(
        ok_cast("Data::This.() => 1"),
        "(fn mut Data::This() Data {(expr 1)})"
    );
    assert_eq!(
        ok_cast("pub const Data::This.(x int) { 1 }"),
        "(fn pub const Data::This(x:int) Data {(expr 1)})"
    );
    assert_eq!(
        ok_cast("List<int>::This.(x int) => 1"),
        "(fn mut List<int>::This(x:int) List<int> {(expr 1)})"
    );
    assert_eq!(
        ok_cast("u8::This.(c char) => 1"),
        "(fn mut u8::This(c:char) u8 {(expr 1)})"
    );
}

#[test]
fn cast_errors() {
    let fails = |source: &str, kind: FaultTag| {
        let result = outcome(source, |parser| cast_definition(parser).map(|id| vec![id]));
        assert_eq!(result.shown, "<abort>", "{source}");
        assert!(
            result.faults.iter().any(|(_, message)| *message == kind),
            "{source}: {:?}",
            result.faults
        );
    };

    // exactly one parameter
    fails(
        "Data::This.(a int, b int) => 1",
        FaultTag::CastParameterCount,
    );
    fails("Data::This.(a int)", FaultTag::ExpectedFunctionBody);
    fails("Data::That.(a int) => 1", FaultTag::ExpectedExactToken);
    fails("Data::This(a int) => 1", FaultTag::ExpectedExactToken);
    fails("Data::This.(a int", FaultTag::ExpectedExactToken);
}

#[test]
fn a_bad_cast_parameter_is_skipped_like_any_other() {
    let result = outcome("Data::This.(a) => 1", |parser| {
        cast_definition(parser).map(|id| vec![id])
    });
    assert_eq!(result.shown, "(fn mut Data::This() Data {(expr 1)})");
    assert_eq!(
        result.faults,
        [(FaultMode::Error, FaultTag::ExpectedType)],
        "{:?}",
        result.faults
    );
}

#[test]
fn a_cast_in_a_method_block_has_the_block_type_as_receiver() {
    let result = outcome(
        "Data::{\n This.(name str) => 1\n This.() => 2\n value(&this) int => 3\n}",
        |parser| {
            let mut statements = vec![];
            method_block(parser, &mut statements).map(|_| statements)
        },
    );
    assert!(result.faults.is_empty(), "{:?}", result.faults);
    assert_eq!(
        result.shown,
        "(fn mut Data::This(name:str) Data {(expr 1)}) | (fn mut Data::This() Data {(expr 2)}) | (fn mut Data::value(&this) int {(expr 3)})"
    );

    let result = outcome("Data::{ This.(a int, b int) => 1\n a() {} }", |parser| {
        let mut statements = vec![];
        method_block(parser, &mut statements).map(|_| statements)
    });
    assert_eq!(
        result.faults,
        [(FaultMode::Error, FaultTag::CastParameterCount)],
        "{:?}",
        result.faults
    );
    assert_eq!(result.shown, "(fn mut Data::a() none {})");
}

#[test]
fn an_unclosed_method_block_is_one_fault() {
    let result = outcome("Data::{ a() {}", |parser| {
        let mut statements = vec![];
        method_block(parser, &mut statements).map(|_| statements)
    });
    assert_eq!(result.shown, "<abort>");
    assert_eq!(
        result.faults,
        [(FaultMode::Error, FaultTag::ExpectedExactToken)]
    );
}

#[test]
fn visibility_forms() {
    let parse = |source: &str| {
        let Run {
            result,
            left,
            faults,
        } = run(source, |parser| visibility(parser.cursor()));
        (result, left, faults.len())
    };

    assert_eq!(parse("a"), (Ok(Visibility::Private), "a".to_string(), 0));
    assert_eq!(parse("pub a"), (Ok(Visibility::Pub), "a".to_string(), 0));
    assert_eq!(
        parse("pub(crate) a"),
        (Ok(Visibility::PubCrate), "a".to_string(), 0)
    );
    assert_eq!(
        parse("pub(this) a"),
        (Ok(Visibility::PubThis), "a".to_string(), 0)
    );
    assert_eq!(
        parse("pub ( this ) a"),
        (Ok(Visibility::PubThis), "a".to_string(), 0)
    );
    assert!(parse("pub(this a").0.is_err());
    assert_eq!(
        parse("pub ( crate ) a"),
        (Ok(Visibility::PubCrate), "a".to_string(), 0)
    );
    // a `(` that is not a restriction belongs to what follows
    assert_eq!(
        parse("pub (int, int) a"),
        (Ok(Visibility::Pub), "( int , int ) a".to_string(), 0)
    );
    assert!(parse("pub(crate a").0.is_err());
}

#[test]
fn this_parameter_forms() {
    let parse = |source: &str| run(source, |parser| this_parameter(parser.cursor())).result;
    let new = |ty: ThisType| Some(ParameterThis { ty, lifetime: None });

    assert_eq!(parse("this"), new(ThisType::HAS_THIS));
    assert_eq!(
        parse("&this"),
        new(ThisType::HAS_THIS.add(ThisType::HAS_REF))
    );
    assert_eq!(
        parse("&mut this"),
        new(ThisType::HAS_THIS
            .add(ThisType::HAS_REF)
            .add(ThisType::HAS_MUT))
    );
    assert_eq!(parse("a"), None);
    assert_eq!(parse("&a"), None);
    assert_eq!(parse("&mut a"), None);

    // a failed match consumes nothing
    let Run { left, .. } = run("&mut a", |parser| this_parameter(parser.cursor()));
    assert_eq!(left, "& mut a");
}

#[test]
fn every_prefix_of_a_function_terminates() {
    let source = "pub(crate) const add<T: A + B, U>(a T, b &mut U = 1) List<int> where T: C { x := 1\n return a }";
    for end in 0..=source.len() {
        let _ = run(&source[..end], |parser| {
            function(parser, FunctionScope::File).is_ok()
        });
        let _ = run(&source[..end], |parser| {
            let mut statements = vec![];
            method_block(parser, &mut statements).is_ok()
        });
    }
}
