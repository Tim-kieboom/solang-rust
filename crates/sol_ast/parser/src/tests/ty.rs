use crate::FaultTag;
use ast::TypeNode;

use crate::tests::{Run, run, utils::show_type};
use crate::{AbortResult, FaultKind, HasCursor, ty::*};

/// Compact text for a type, so a test can assert the whole tree in one line.
fn show(ty: &TypeNode) -> String {
    show_type(ty)
}

/// Parses `src` as a type, expecting no fault and nothing left over.
fn parse(src: &str) -> String {
    let Run {
        result,
        faults,
        left,
    } = run(src, |p| ty(p));
    assert!(
        faults.is_empty(),
        "{src}: {:?}",
        faults
            .iter()
            .map(|f| f.kind.to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(left, "", "{src}");
    result
        .map(|t| show(&t))
        .unwrap_or_else(|_| "<abort>".into())
}

/// Parses `src` as a type, expecting exactly one fault.
fn fails(src: &str) -> Run<AbortResult<TypeNode>> {
    let run = run(src, |p| ty(p));
    assert!(run.result.is_err(), "{src}");
    assert_eq!(
        run.faults.len(),
        1,
        "{src}: {:?}",
        run.faults
            .iter()
            .map(|f| f.kind.to_string())
            .collect::<Vec<_>>()
    );
    run
}

#[test]
fn primitives_and_names() {
    assert_eq!(parse("int"), "int");
    assert_eq!(parse("u8"), "u8");
    assert_eq!(parse("none"), "none");
    assert_eq!(parse("Data"), "Data");
    assert_eq!(parse("This"), "This");
}

#[test]
fn generics() {
    assert_eq!(parse("List<int>"), "List<int>");
    assert_eq!(parse("Map<str, int>"), "Map<str,int>");
    assert_eq!(parse("Map< str , int >"), "Map<str,int>");
    assert_eq!(parse("Map<\n str,\n int,\n>"), "Map<str,int>");
    assert_eq!(parse("Pair<int, List<str>>"), "Pair<int,List<str>>");
    assert_eq!(parse("Map<str, List<int>>"), "Map<str,List<int>>");
    assert_eq!(parse("A<B<C<int>>>"), "A<B<C<int>>>");
    assert_eq!(parse("A<B<C<D<int>>>>"), "A<B<C<D<int>>>>");
    assert_eq!(parse("A<B<int>, C<str>>"), "A<B<int>,C<str>>");
}

#[test]
fn nested_generics_split_the_shift_token_and_leave_the_next_token() {
    let Run {
        result,
        left,
        faults,
    } = run("List<List<int>> := 1", |p| ty(p));
    assert!(faults.is_empty());
    assert_eq!(
        result.map(|t| show(&t)).unwrap_or_default(),
        "List<List<int>>"
    );
    assert_eq!(left, ":= 1");
}

#[test]
fn references_and_pointers() {
    assert_eq!(parse("&int"), "&int");
    assert_eq!(parse("&mut int"), "&mut int");
    assert_eq!(parse("&&int"), "&&int");
    assert_eq!(parse("& & mut int"), "&&mut int");
    assert_eq!(parse("&List<int>"), "&List<int>");
    assert_eq!(parse("*int"), "*int");
    assert_eq!(parse("**int"), "**int");
    assert_eq!(parse("*&int"), "*&int");
}

#[test]
fn tuples() {
    assert_eq!(parse("(int)"), "(int)");
    assert_eq!(parse("(int, str)"), "(int,str)");
    assert_eq!(parse("(int, str,)"), "(int,str)");
    assert_eq!(parse("(int, (str, bool))"), "(int,(str,bool))");
    assert_eq!(parse("(List<int>, &str)"), "(List<int>,&str)");
    assert_eq!(parse("(\n int,\n str,\n)"), "(int,str)");
}

#[test]
fn named_tuples() {
    assert_eq!(parse("(id int, name str)"), "(id:int,name:str)");
    assert_eq!(parse("(a &int, b List<int>)"), "(a:&int,b:List<int>)");
    assert_eq!(parse("(p (int, int), q [3]int)"), "(p:(int,int),q:[3]int)");
}

#[test]
fn a_type_name_before_generics_is_not_a_field_name() {
    // `Foo<int>`: the ident is followed by `<`, which does not start a type
    assert_eq!(parse("(Foo<int>, Bar)"), "(Foo<int>,Bar)");
}

#[test]
fn a_length_may_be_an_expression() {
    for source in [
        "[N]int",
        "[N * 2]int",
        "[size()]int",
        "[(1 + 2)]u8",
        "[a.b]u8",
        "[2][N * 2]int",
        "List<[N * 2]u8>",
        "Map<int, &[N * 2]u8>",
        "List<?[size()]u8>",
        "List<[2][N * 2]u8>",
    ] {
        let Run { faults, left, .. } = run(source, |p| ty(p));
        assert!(faults.is_empty(), "{source}");
        assert_eq!(left, "", "{source}");
    }
}

#[test]
fn arrays() {
    assert_eq!(parse("[3]int"), "[3]int");
    assert_eq!(parse("[_]int"), "[_]int");
    assert_eq!(parse("[]int"), "[]int");
    assert_eq!(parse("[&]int"), "[&]int");
    assert_eq!(parse("[&mut]int"), "[&mut]int");
    assert_eq!(parse("[dyn]int"), "[dyn]int");
    assert_eq!(parse("[2][3]int"), "[2][3]int");
    assert_eq!(parse("[dyn]List<[3]int>"), "[dyn]List<[3]int>");
    assert_eq!(parse("&[&]int"), "&[&]int");
    assert_eq!(parse("[3] int"), "[3]int");
}

#[test]
fn a_type_stops_where_the_type_ends() {
    let Run { left, .. } = run("int := 1", |p| ty(p));
    assert_eq!(left, ":= 1");
    let Run { left, .. } = run("[3]int := 1", |p| ty(p));
    assert_eq!(left, ":= 1");
    let Run { left, .. } = run("&mut List<int> { }", |p| ty(p));
    assert_eq!(left, "{ }");
}

#[test]
fn no_type_is_one_fault_and_consumes_nothing() {
    let r = fails("1");
    assert_eq!(r.left, "1");
    let r = fails(":=");
    assert_eq!(r.left, ":=");
    let r = fails("");
    assert_eq!(r.left, "");
    assert!(matches!(r.faults[0].kind, FaultKind::ExpectedType));
}

#[test]
fn a_trailing_comma_in_type_arguments_is_fine() {
    assert_eq!(parse("Map<str, >"), "Map<str>");
}

#[test]
fn broken_types_are_one_fault() {
    fails("()");
    fails("List<>");
    fails("List<int");
    fails("(int, id str)"); // mixed named and unnamed
    fails("[3 := 1"); // unclosed
    fails("[+]int");
    fails("[3]"); // no element
    fails("&");
    fails("*");
}

#[test]
fn a_bad_generic_argument_does_not_lose_the_rest() {
    // `1` is not a type; the list recovers at `>` and `List<..>` is then an empty-args fault: still one
    // fault for the bad argument plus the empty list is reported once
    let run = run("List<1> := 1", |p| ty(p));
    let kinds: Vec<_> = run.faults.iter().map(|f| f.kind.tag()).collect();
    assert_eq!(
        kinds,
        [FaultTag::ExpectedType, FaultTag::EmptyTypeArguments]
    );
    assert_eq!(run.left, ":= 1");
}

#[test]
fn deep_nesting_is_a_fault_not_a_stack_overflow() {
    let src = format!("{}int", "&".repeat(10_000));
    let deep = run(&src, |p| ty(p));
    assert!(deep.result.is_err());
    assert_eq!(deep.faults.len(), 1);
    assert!(deep.faults[0].kind.tag() == FaultTag::NestedTooDeeply);

    let src = format!("{}int{}", "List<".repeat(10_000), ">".repeat(10_000));
    let deep = crate::tests::run(&src, |p| ty(p));
    assert!(deep.result.is_err());
    assert!(
        deep.faults
            .iter()
            .any(|f| f.kind.tag() == FaultTag::NestedTooDeeply)
    );
}

#[test]
fn depth_is_restored_after_a_type() {
    let run = run("(int, [3]List<int>)", |p| {
        let result = ty(p);
        (result.is_ok(), p.depth().level())
    });
    assert_eq!(run.result, (true, 0));
}

#[test]
fn starts_type_matches_what_a_type_can_begin_with() {
    let kinds = |src: &str| run(src, |p| starts_type(p.cursor().kind())).result;
    for src in ["int", "Data", "&x", "&&x", "*x", "**x", "(a)", "[3]int"] {
        assert!(kinds(src), "{src}");
    }
    for src in [":=", "1", "{", ")", ",", "mut", "."] {
        assert!(!kinds(src), "{src}");
    }
}

#[test]
fn every_prefix_of_a_type_terminates() {
    let src = "Map<str, List<[3]&mut (id int, tags [dyn]Tag)>>";
    for end in 0..=src.len() {
        let _ = run(&src[..end], |p| ty(p));
    }
}

#[test]
fn option_view_dyn_and_impl_types() {
    assert_eq!(parse("?int"), "?int");
    assert_eq!(parse("?&T"), "?&T");
    assert_eq!(parse("Lexer&"), "Lexer&");
    assert_eq!(parse("Lexer&'a"), "Lexer&'a");
    assert_eq!(parse("Pair&['a, 'b]"), "Pair&['a,'b]");
    assert_eq!(parse("Iter<int>&"), "Iter<int>&");
    assert_eq!(parse("[dyn]Arc<dyn Shape>"), "[dyn]Arc<dyn Shape>");
    assert_eq!(parse("&dyn Display"), "&dyn Display");
    assert_eq!(parse("dyn Shape + Send"), "dyn Shape+Send");
    assert_eq!(parse("impl Iterator<Item>"), "impl Iterator<Item>");
    assert_eq!(parse("?Token&'This"), "?Token&'This");
}

#[test]
fn an_associated_type_binding_is_a_generic_argument() {
    assert_eq!(parse("Iterator<Item = &'a str>"), "Iterator<Item=&'a str>");
    assert_eq!(
        parse("impl Iterator<Item = int>"),
        "impl Iterator<Item=int>"
    );
}

#[test]
fn function_types() {
    assert_eq!(parse("Fn(int) bool"), "Fn(int) bool");
    assert_eq!(parse("Fn(Report)"), "Fn(Report)");
    assert_eq!(parse("FnMut(&T, int) ?none"), "FnMut(&T,int) ?none");
    assert_eq!(parse("[dyn]Fn(Report)"), "[dyn]Fn(Report)");
    assert_eq!(parse("async Fn(int) str"), "Fn(int) str");
}

#[test]
fn a_long_list_of_type_arguments_is_still_a_generic_call() {
    // review, Minor: the lookahead had a limit of 64 tokens and then read the `<` as a comparison
    let arguments = vec!["int"; 40].join(", ");
    let source = format!("f() {{ a := g<{arguments}>(1) }}");

    let code = super::file::ok(&source);

    assert!(code.contains(&format!("g<{arguments}>(1)")), "{code}");
}

#[test]
fn types_named_from_a_root() {
    for source in ["crate.a.Point", "crate.this.Point", "extern.serde.Map<int>"] {
        assert_eq!(parse(source), source);
    }
}
