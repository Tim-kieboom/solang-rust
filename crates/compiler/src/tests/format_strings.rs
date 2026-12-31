//! f-strings (GRAMMAR lexical `FSTRING`): `{expr}` and `{expr:?}` inside `f".."` build an owned `str`.

use faults::Faultable;
use typeck::TypeFaultTag;

use super::{enums::assert_faults, output::writes, printing::compiled};
use crate::CompileFault;

/// What `println` of each of `lines` writes.
#[track_caller]
fn prints(declarations: &str, body: &str, expected: &[&str]) {
    let source = format!("{declarations}\npub main() {{\n{body}\n}}");
    let (output, errors) = writes(&source, usize::MAX);
    assert_eq!(output, expected, "{source}");
    assert_eq!(errors, [""; 0], "{source}");
}

#[test]
fn text_without_a_hole_is_an_owned_str() {
    prints(
        "",
        "    s str := f\"end of input\"\n    println(s)\n    println(f\"\")",
        &["end of input\n", "\n"],
    );
}

#[test]
fn a_hole_writes_the_value_between_the_text() {
    prints(
        "",
        "    port := 8080\n    println(f\"0.0.0.0:{port}\")\n    println(f\"{port}{true} and {\"text\"}\")",
        &["0.0.0.0:8080\n", "8080true and text\n"],
    );
}

#[test]
fn a_hole_holds_an_expression() {
    prints(
        "struct P(x int)\ndouble(x int) int => x * 2",
        "    p := P(x: 4)\n    println(f\"{p.x + 1} {double(x: p.x)} {if p.x > 0 { \"yes\" } else { \"no\" }}\")",
        &["5 8 yes\n"],
    );
}

#[test]
fn braces_are_written_twice_and_escapes_are_resolved() {
    prints("", "    println(f\"{{{1}}}\\t\\\"\")", &["{1}\t\"\n"]);
}

#[test]
fn a_value_is_read_and_not_moved() {
    prints(
        "",
        "    name str := f\"sol\"\n    a := f\"<{name}>\"\n    println(&a)\n    println(f\"{name}{a}\")",
        &["<sol>\n", "sol<sol>\n"],
    );
}

#[test]
fn a_question_mark_asks_for_debug() {
    prints("", "    println(f\"{-3:?} {true:?}\")", &["-3 true\n"]);
}

#[test]
fn a_type_with_its_own_fmt_is_written_with_it() {
    prints(
        "import std.fmt.{Formatter, FmtError}\nstruct Point(x int, y int)\nPoint::impl Display fmt(&this, f &mut Formatter&) Res<none, FmtError> {\n    f.write(\"a point\")\n}",
        "    println(f\"at {Point(x: 1, y: 2)}\")",
        &["at a point\n"],
    );
}

#[test]
fn a_value_without_display_does_not_go_into_a_hole() {
    assert_faults(
        "struct P(x int)\nf() str => f\"{P(x: 1)}\"",
        &[TypeFaultTag::BoundNotMet],
    );
}

#[test]
fn another_format_spec_is_not_built_yet() {
    assert_faults("f() str => f\"{1:x}\"", &[TypeFaultTag::NotYetSupported]);
}

/// What the source says where the fault of `source` is.
#[track_caller]
fn faulted(source: &str) -> String {
    let (compiler, _) = compiled(source);
    let [fault] = compiler.faults() else {
        panic!("{:?}", compiler.faults());
    };
    let CompileFault::Type(fault) = fault else {
        panic!("{fault:?}");
    };
    let span = fault.span();
    assert_eq!(span.start.line, span.end.line, "{source}");
    let line = source.lines().nth(span.start.line - 1).expect("the line");
    let columns = span.start.offset..span.end.offset;
    line.chars()
        .skip(columns.start)
        .take(columns.len())
        .collect()
}

#[test]
fn a_fault_inside_a_hole_points_into_the_string() {
    assert_eq!(faulted("f(a int) str => f\"é {a + true} \""), "a + true");
    assert_eq!(
        faulted("f(a int) str {\n    x := 1\n    f\"one\ntwo {a + true}\"\n}"),
        "a + true"
    );
}

#[test]
fn a_width_pads_with_the_fill_on_the_side_of_the_alignment() {
    prints(
        "",
        "    println(f\"{\"ab\":4}|{\"ab\":>4}|{\"ab\":*^6}|{true:>6}|{'é':<3}|\")\n    println(f\"{7:4}|{7:<4}|{-7:^4}|{\"abc\":2}|\")",
        &["ab  |  ab|**ab**|  true|é  |\n", "   7|7   | -7 |abc|\n"],
    );
}

#[test]
fn a_sign_and_zeros_are_for_numbers() {
    prints(
        "",
        "    println(f\"{7:+} {-7:+} {7:05} {-7:05} {7:+05}\")",
        &["+7 -7 00007 -0007 +0007\n"],
    );
}

#[test]
fn a_precision_cuts_text_and_rounds_a_float_half_to_even() {
    prints(
        "",
        "    println(f\"{\"abcdef\":.3}|{3.14159:.2}|{-2.5:.0}|{0.125:.2}|{1.0:.3}|{3.14159:8.2}|\")\n    println(f\"{1234567.891:.1} {-0.0005:.3}\")",
        &["abc|3.14|-2|0.12|1.000|    3.14|\n", "1234567.9 -0.001\n"],
    );
}

#[test]
fn a_width_and_a_precision_can_be_expressions() {
    prints(
        "",
        "    w := 8uint\n    p := 2uint\n    println(f\"{3.14159:>{w}.{p}}|{3.14159:.{p + 1}}|{5:{w}}|\")",
        &["    3.14|3.142|       5|\n"],
    );
}

#[test]
fn a_fmt_of_its_own_pads_with_the_spec_it_is_given() {
    prints(
        "import std.fmt.{Formatter, FmtRes}\nstruct Name(text str)\nName::impl Display fmt(&this, f &mut Formatter&) FmtRes => f.pad(&this.text)\nstruct Wide(n int)\nWide::impl Display fmt(&this, f &mut Formatter&) FmtRes {\n    match f.spec().width {\n        .Some(w) => f.write(&f\"{w}\"),\n        .None => f.write(\"none\"),\n    }\n}",
        "    println(f\"[{Name(text: f\"sol\"):>5}] [{Name(text: f\"sol\")}]\")\n    println(f\"{Wide(n: 1):12} {Wide(n: 1)}\")",
        &["[  sol] [sol]\n", "12 none\n"],
    );
}

#[test]
fn a_debug_takes_a_width_too() {
    prints(
        "",
        "    println(f\"{\"a\":>5?}|{'b':4?}|\")",
        &["  \"a\"|'b' |\n"],
    );
}
