//! Constants in types: the length of a fixed array `[N]T` is a `const` expression of type `uint`, worked out
//! at compile time (GRAMMAR 3 and 5.13).

use thir::Item;

use super::typeck_items::compiled;

#[track_caller]
fn gives(source: &str, expected: &[&str]) {
    let (compiler, _) = compiled(source);
    let names: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(names, expected, "{source}");
}

/// `source` has a function `takes` that takes a `&[..]u8`; an array of `length` fits it and one that is one
/// longer does not.
#[track_caller]
fn has_length(source: &str, length: u64) {
    gives(
        &format!("{source}\nfits(a &[{length}]u8) {{ takes(a) }}"),
        &[],
    );
    let longer = length + 1;
    gives(
        &format!("{source}\nfits(a &[{longer}]u8) {{ takes(a) }}"),
        &["MismatchedTypes"],
    );
}

#[test]
fn a_constant_is_a_length() {
    has_length("const N uint := 4\ntakes(a &[N]u8) {}", 4);
    has_length("takes(a &[N]u8) {}\nconst N uint := 4", 4);
}

#[test]
fn an_expression_of_constants_and_const_functions_is_a_length() {
    has_length("const N uint := 2\ntakes(a &[N * 2 + 1]u8) {}", 5);
    has_length(
        "const bytes(bits uint) uint => bits / 8\ntakes(a &[bytes(64)]u8) {}",
        8,
    );
    has_length("takes(a &[(1 + 2) * 2]u8) {}", 6);
}

#[test]
fn a_length_in_a_body_and_in_a_constant_that_counts_one() {
    gives("const N uint := 2\nf(a &[4]u8) { b &[N * 2]u8 := a }", &[]);
    has_length(
        "const N uint := 2\nconst M uint := N + 1\ntakes(a &[M]u8) {}",
        3,
    );
}

#[test]
fn a_field_has_the_size_of_its_length() {
    let (compiler, krate) = compiled("const N uint := 3\nstruct S(buf [N * 4]u16)\nf(s S) {}");
    let data = compiler.crate_data(krate).expect("compiled");
    let parameter = data
        .thir()
        .items()
        .find_map(|(_, item)| match item {
            Item::Function(signature) => Some(signature.parameters[0].r#type),
            _ => None,
        })
        .expect("a function");
    let layout = layout::layout_of(
        data.thir(),
        data.thir().types(),
        crate::Target::default(),
        parameter,
    );
    assert_eq!(layout.map(|layout| layout.size), Ok(24));
}

#[test]
fn another_module_reads_the_field_of_a_computed_length() {
    let main = "import crate.a.{S, N}\nf(s &S) &[N]u8 => &s.buf\n";
    let a = "pub const N uint := 1 + 1\npub struct S(pub buf [N * N]u8)\n";
    let (compiler, _) = super::typeck_items::compiled_for(
        crate::Target::default(),
        &[(super::root_file(main), main), ("<crate>/src/a/a.sol", a)],
    );
    let names: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(names, ["MismatchedTypes"]);
}

#[test]
fn a_length_is_a_uint() {
    gives("f(a &[1 == 1]u8) {}", &["MismatchedTypes"]);
    // an untyped integer constant is an `int` (GRAMMAR 5.24), and nothing converts it
    gives("const N := 2\nf(a &[N]u8) {}", &["MismatchedTypes"]);
    gives("f(a &[1 - 2]u8) {}", &["ConstOverflow"]);
    gives("f(a &[1 / 0]u8) {}", &["ConstDivideByZero"]);
}

#[test]
fn a_length_is_const_code() {
    gives("two() uint => 2\nf(a &[two()]u8) {}", &["NotYetSupported"]);
    gives("f(a &[nope]u8) {}", &["UnknownName"]);
}

#[test]
fn a_length_of_a_constant_that_needs_itself_is_said_once() {
    gives(
        "const N uint := M\nconst M uint := N\nf(a &[N]u8) {}",
        &["ConstCycle"],
    );
}

#[test]
fn a_length_that_fails_is_said_once() {
    gives(
        "const N uint := 1 / 0\nstruct S(a [N]u8, b [N + 1]u8)\nf(s S) {}",
        &["ConstDivideByZero"],
    );
}

#[test]
fn a_length_may_be_the_size_of_a_type_with_a_computed_length() {
    has_length(
        "import std.mem.sizeOf\nconst N uint := 4\nstruct S(a [N]u8)\ntakes(a &[sizeOf<S>()]u8) {}",
        4,
    );
}

#[test]
fn a_computed_length_stands_in_the_type_argument_of_a_call() {
    for argument in ["[N + 2]u8", "&[N + 2]u8", "[2][N - 1]u8", "?[N / 2]u8"] {
        let source =
            format!("import std.mem.sizeOf\nconst N uint := 2\nf() uint => sizeOf<{argument}>()");
        let (compiler, _) = compiled(&source);
        let parsed: Vec<_> = compiler
            .faults()
            .iter()
            .filter(|fault| matches!(fault, crate::CompileFault::Parse(_)))
            .collect();
        assert!(parsed.is_empty(), "{source}\n{parsed:?}");
    }
}
