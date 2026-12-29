//! Lifetime syntax and view types on signatures, types and bodies (GRAMMAR 3.1). Every `err` line of that
//! section that typeck decides is a case here, beside the `ok` lines.

use faults::Faultable;
use typeck::TypeFaultTag::{self, *};

use super::typeck_items::compiled;
use crate::CompileFault;

/// The tags of the type faults of `source`.
fn faults(source: &str) -> Vec<TypeFaultTag> {
    let (compiler, _) = compiled(source);
    compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Type(fault) => Some(fault.kind().tag()),
            _ => None,
        })
        .collect()
}

#[track_caller]
fn accepts(source: &str) {
    assert_eq!(faults(source), [], "{source}");
}

#[track_caller]
fn rejects(source: &str, expected: TypeFaultTag) {
    assert_eq!(faults(source), [expected], "{source}");
}

#[test]
fn elision_gives_the_output_the_lifetime_of_an_input() {
    accepts("first(list [&]int, other int) &int => first(list, other)");
    accepts("longest(a &str, b &str) &str => a");
    accepts("struct One(n int)::{\n    get(&this) &int => &this.n\n}");
    accepts("name() &'static str => \"sol\"");
    accepts("same(x &'static str) &str => x");
}

#[test]
fn an_output_without_an_input_is_missing_a_lifetime() {
    rejects("name() &str => \"sol\"", MissingLifetime);
    rejects("name() ?&str => .None", MissingLifetime);
    rejects(
        "struct View&(x &int)\nmake() View& => make()",
        MissingLifetime,
    );
    rejects("trait Named {\n    name() &str\n}", MissingLifetime);
}

#[test]
fn a_constant_elides_to_static() {
    accepts("const NAME &str := \"a\"");
}

#[test]
fn named_lifetimes_are_introduced_by_the_signature() {
    accepts("longest(a &'a str, b &'a str) &'a str => a");
    accepts("first(a &'a str, b &str) &'a str => a");
    accepts("pick(a &'a int, b &'b int) &'a int where 'b: 'a => a");
    accepts("body(x &'a int) &'a int {\n    y &'a int := x\n    y\n}");
    accepts("wrap<T: 'static>(v T) T => v");
}

#[test]
fn a_signature_lifetime_used_once_is_a_fault() {
    rejects(
        "longest(a &'a str, b &'a str) &'b str => a",
        SingleUseLifetime,
    );
    rejects("holder(x &'a int) int => 0", SingleUseLifetime);
}

#[test]
fn a_body_introduces_no_lifetime() {
    rejects("body(x &int) {\n    y &'a int := x\n}", UndeclaredLifetime);
    rejects("const NAME &'a str := \"a\"", UndeclaredLifetime);
}

#[test]
fn this_lifetime_exists_in_a_view_types_blocks_only() {
    accepts("struct Words&(text &str)::{\n    word(&this) &'This str => this.text\n}");
    rejects("helper(x &str) &'This str => x", UndeclaredLifetime);
    rejects(
        "struct One(n int)::{\n    get(&this) &'This int => &this.n\n}",
        UndeclaredLifetime,
    );
}

#[test]
fn a_type_declares_its_lifetimes() {
    accepts("struct Pair&['a, 'b](a &'a int, b &'b int)");
    accepts("struct View&['a](data [&'a]u8, mutData [&'a mut]u8)");
    accepts("struct View&['a](data &int, other &'a int)");
    accepts("struct View&(data [&]u8, mutData [&mut]u8)");
    accepts("struct Name&(text &'static str)");
    accepts("struct Plain(text &'static str)");
    accepts("enum Token&(Ident(&str), Num(int))");
    rejects("struct View(data &'a int)", UndeclaredLifetime);
    rejects(
        "struct View&['a](data &'b int, other &'a int)",
        UndeclaredLifetime,
    );
    rejects("struct View&['a, 'b](data &'a int)", UnusedLifetime);
}

#[test]
fn a_type_that_holds_references_is_a_view() {
    rejects("struct Lexer(src &str)", MissingLifetime);
    rejects("struct Lexer(words [dyn]&str)", MissingLifetime);
    rejects("enum Token(Ident(&str), Num(int))", MissingLifetime);
    rejects(
        "struct Words&(text &str)\nstruct Held(words Words&)",
        MissingLifetime,
    );
    rejects(
        "struct Pair&['a, 'b](a &'a int, b &'b int, c &int)",
        MissingLifetime,
    );
}

#[test]
fn a_view_type_is_written_with_its_marker() {
    let words = "struct Words&(text &str)\n";
    accepts(&format!("{words}lex(src &str) Words& => Words(text: src)"));
    accepts(&format!("{words}struct Held&(words Words&)"));
    accepts(&format!(
        "{words}Words::{{\n    make(src &str) This& => This(text: src)\n}}"
    ));
    rejects(
        &format!("{words}lex(src &str) Words => Words(text: src)"),
        MissingViewMarker,
    );
    rejects(
        &format!("{words}struct Held&(words Words)"),
        MissingViewMarker,
    );
    rejects(
        &format!("{words}lex(src &str) {{\n    out := [dyn]Words.()\n}}"),
        MissingViewMarker,
    );
    accepts(&format!(
        "{words}lex(src &str) {{\n    out := [dyn]Words&.()\n}}"
    ));
}

#[test]
fn only_a_view_has_the_marker() {
    rejects("struct Data(n int)\nf(x Data&) {}", NotAView);
    rejects("f(x str&) {}", NotAView);
    rejects(
        "struct Data(n int)\nData&['a]::{\n    f(x &'a int, y &'a int) {}\n}",
        NotAView,
    );
}

#[test]
fn a_view_is_given_as_many_lifetimes_as_it_has() {
    let pair = "struct Pair&['a, 'b](a &'a int, b &'b int)\n";
    accepts(&format!("{pair}f(p Pair&) {{}}"));
    accepts(&format!("{pair}f(p Pair&['a, 'a]) {{}}"));
    accepts(&format!("{pair}f(p Pair&['_, '_]) {{}}"));
    accepts(&format!(
        "{pair}Pair&['a, 'b]::{{\n    first(&this) &'a int => this.a\n}}"
    ));
    rejects(
        &format!("{pair}f(p Pair&'a, x &'a int) {{}}"),
        LifetimeCount,
    );
    rejects(
        "struct Words&(text &str)\nf(w Words&['a, 'a]) {}",
        LifetimeCount,
    );
}

/// The parser reports one in an expression, `Words&.make(src)`.
#[test]
fn the_head_of_a_block_has_no_bare_marker() {
    rejects(
        "struct Words&(text &str)\nWords&::{\n    size(&this) uint => 0\n    clear(&this) {}\n}",
        ViewMarkerOnName,
    );
}

#[test]
fn a_mutable_reference_in_a_view_does_not_hold_the_views_lifetime() {
    let lexer = "struct Lexer&(src &str)\n";
    accepts("struct Writer&(out &mut [dyn]u8, written uint)");
    accepts(&format!("{lexer}struct Parser&(lexer Lexer&, depth uint)"));
    accepts(&format!(
        "{lexer}struct Parser&['a, 'src](lexer &'a mut Lexer&'src)"
    ));
    rejects(
        &format!("{lexer}struct Parser&(lexer &mut Lexer&)"),
        MutBorrowsView,
    );
    rejects("struct Holder&(out &mut [dyn]&str)", MutBorrowsView);
}

#[test]
fn a_trailing_block_sees_the_lifetimes_of_its_declaration() {
    accepts(
        "struct Report&['src, 'f](source &'src str, fault &'f str)::{\n    make(source &'src str, fault &'f str) This => This(source:, fault:)\n    line(&this) &'src str => this.source\n}",
    );
    // and so does an impl in it
    accepts(
        "trait Text {\n    text(&this) &str\n}\nstruct R&['a](s &'a str)::{\n    impl Text {\n        text(&this) &'a str => this.s\n    }\n}",
    );
    // a block of its own has only what its head names
    rejects(
        "struct V&['a](s &'a str)\nV::{\n    f(&this, x &'a str) {}\n}",
        SingleUseLifetime,
    );
}
