//! Printing through `Display` (docs/PRELUDE.md 2 and 4): `print`, `println` and `eprintln` write any value
//! that has a `Display` impl to the console.

use faults::Faultable;
use interpreter::Leftover;

use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

fn compiled(source: &str) -> (Compiler, ast::CrateId) {
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiled");
    (compiler, krate)
}

/// What `main` of `source` writes to standard output and to the error stream.
#[track_caller]
fn streams(source: &str) -> (String, String) {
    let (compiler, krate) = compiled(source);
    assert!(
        compiler.faults().is_empty(),
        "{:?}\n{source}",
        compiler.faults()
    );
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let result = compiler
        .run_main(krate, &mut output, &mut errors)
        .expect("a `main`");
    assert_eq!(result, Ok(Leftover::default()), "{source}");
    (
        String::from_utf8_lossy(&output).into_owned(),
        String::from_utf8_lossy(&errors).into_owned(),
    )
}

/// What a run of `main` leaves allocated.
#[track_caller]
pub(super) fn left_over(source: &str) -> Leftover {
    let (compiler, krate) = compiled(source);
    assert!(
        compiler.faults().is_empty(),
        "{:?}\n{source}",
        compiler.faults()
    );
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    compiler
        .run_main(krate, &mut output, &mut errors)
        .expect("a `main`")
        .expect("a run that ends")
}

#[track_caller]
pub(super) fn prints(source: &str, expected: &str) {
    assert_eq!(
        streams(source),
        (expected.to_string(), String::new()),
        "{source}"
    );
}

#[test]
fn print_ends_no_line_and_println_does() {
    prints(
        "pub main() {\n    print(\"a\")\n    print(\"b\")\n    println(\"héllo\")\n    println(\"\")\n}",
        "abhéllo\n\n",
    );
}

#[test]
fn eprintln_writes_to_the_error_stream() {
    assert_eq!(
        streams("pub main() {\n    eprintln(\"bad\")\n    println(\"good\")\n    eprintln(7)\n}"),
        ("good\n".to_string(), "bad\n7\n".to_string())
    );
}

#[test]
fn numbers_print_in_decimal() {
    prints(
        "pub main() {\n    println(0)\n    println(-1203)\n    println(-10)\n    println(-2147483647 - 1)\n}",
        "0\n-1203\n-10\n-2147483648\n",
    );
    prints(
        "f(a i8, b i16, c i64, d u8, e u16, g u32, h u64, i uint) {
    println(a)
    println(b)
    println(c)
    println(d)
    println(e)
    println(g)
    println(h)
    println(i)
}
pub main() { f(-128, -5, -9000000000, 255, 10, 4000000000, 18000000000000000000, 42) }",
        "-128\n-5\n-9000000000\n255\n10\n4000000000\n18000000000000000000\n42\n",
    );
    // wider than a literal can be
    prints(
        "f(x u128, y i128) {\n    println(x * x)\n    println(y * y * -1)\n}\npub main() { f(10000000000, 10000000000) }",
        "100000000000000000000\n-100000000000000000000\n",
    );
}

#[test]
fn a_bool_prints_as_its_word() {
    prints(
        "pub main() {\n    println(1 < 2)\n    println(false)\n}",
        "true\nfalse\n",
    );
}

#[test]
fn a_type_prints_through_its_own_display() {
    prints(
        "struct Point(x int, y int)
Point::impl Display {
    fmt(&this, f &mut Formatter&) Res<none, FmtError> {
        f.write(\"(\")?
        this.x.fmt(f)?
        f.write(\", \")?
        this.y.fmt(f)?
        f.write(\")\")
    }
}
pub main() {
    point := Point(x: 1, y: -2)
    println(&point)
    println(point)
}",
        "(1, -2)\n(1, -2)\n",
    );
}

#[test]
fn a_reference_prints_what_it_refers_to() {
    prints(
        "show<T: Display>(value T) { println(value) }
pub main() {
    number := 5
    text := \"abc\"
    show(&number)
    show(&text)
    show(&&number)
}",
        "5\nabc\n5\n",
    );
}

#[test]
fn a_view_struct_holds_a_reference() {
    prints(
        "struct Pair&(left &int, right &int)
pub main() {
    one := 1
    two := 2
    pair := Pair(left: &one, right: &two)
    println(*pair.left + *pair.right)
}",
        "3\n",
    );
}

#[test]
fn print_int_is_gone() {
    let (compiler, _) = compiled("pub main() { printInt(1) }");

    assert!(
        matches!(compiler.faults(), [CompileFault::Lower(fault)]
            if fault.kind().tag() == lowering::LowerFaultTag::UnknownName),
        "{:?}",
        compiler.faults()
    );
}

#[test]
fn a_type_without_display_is_not_printed() {
    let (compiler, _) = compiled("struct One(n int)\npub main() { println(One(n: 1)) }");

    assert!(
        matches!(compiler.faults(), [CompileFault::Type(_)]),
        "{:?}",
        compiler.faults()
    );
}
