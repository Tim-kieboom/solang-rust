//! The LLVM backend (slice 5): a program runs as an executable and writes what the interpreter writes.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use interpreter::RunError;

use super::printing::compiled;

/// `write` of C, and a number written with it, one digit per call: `println` needs trait objects.
const PRELUDE: &str = "import std.ffi.{Ptr, CInt, CSize, CSSize}
extern \"C\" ( write(fd CInt, buffer Ptr<u8>, length CSize) CSSize )

put(text &str, length uint) {
    _ := write(1, Ptr<u8>.(text), CSize.(length))
}

digits(number u64) {
    if number >= 10u64 {
        digits(number / 10u64)
    }
    _ := write(1, Ptr<u8>.(\"0123456789\").add(uint.lossy(number % 10u64)), CSize.(1))
}

show(value i64) {
    if value < 0i64 {
        put(\"-\", 1)
        digits(u64.lossy(0i64 - value))
    } else {
        digits(u64.lossy(value))
    }
    put(\"\\n\", 1)
}

";

/// A directory of its own for each executable.
fn directory() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("sol-llvm-{}-{number}", std::process::id());
    let directory = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&directory).expect("a temporary directory");
    directory
}

/// What a run writes to standard output and to the error stream, and the status it ends with.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    output: String,
    errors: String,
    status: Option<i32>,
}

impl Run {
    fn new(output: &[u8], errors: &[u8], status: Option<i32>) -> Self {
        Self {
            output: String::from_utf8_lossy(output).into_owned(),
            errors: String::from_utf8_lossy(errors).into_owned(),
            status,
        }
    }
}

/// Builds the executable of `source` and runs it.
#[track_caller]
fn native(source: &str) -> Run {
    let directory = directory();
    let (compiler, krate) = compiled(source);
    assert!(
        compiler.faults().is_empty(),
        "{:?}\n{source}",
        compiler.faults()
    );
    let object = directory.join("program.o");
    let executable = directory.join("program");
    compiler
        .emit_main(krate, &object)
        .expect("a `main`")
        .expect("an object file");
    let linked = Command::new("cc")
        .arg(&object)
        .arg("-o")
        .arg(&executable)
        .arg("-lm")
        .status()
        .expect("`cc` runs");
    assert!(linked.success(), "linking failed\n{source}");
    let run = Command::new(&executable)
        .output()
        .expect("the executable runs");
    let _ = std::fs::remove_dir_all(&directory);
    Run::new(&run.stdout, &run.stderr, run.status.code())
}

/// What the interpreter does with `source`, as a process would show it.
#[track_caller]
fn interpreted(source: &str) -> Run {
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
    let status = match result {
        Ok(_) => 0,
        Err(RunError::MainFailed) => 1,
        Err(RunError::Panicked) => 101,
        Err(error) => panic!("{error:?}\n{source}"),
    };
    Run::new(&output, &errors, Some(status))
}

/// The executable and the interpreter both do what is expected.
#[track_caller]
fn both_end(source: &str, output: &str, errors: &str, status: i32) {
    let expected = Run::new(output.as_bytes(), errors.as_bytes(), Some(status));
    assert_eq!(interpreted(source), expected, "interpreted\n{source}");
    assert_eq!(native(source), expected, "compiled\n{source}");
}

/// The executable writes `expected`, and so does the interpreter.
#[track_caller]
fn both_write(program: &str, expected: &str) {
    both_end(&format!("{PRELUDE}{program}"), expected, "", 0);
}

#[test]
fn a_string_literal_is_written() {
    both_write("pub main() {\n    put(\"héllo\\n\", 7)\n}", "héllo\n");
}

#[test]
fn integers_are_computed_with() {
    both_write(
        "pub main() {\n    show(1 + 2 * 3 - 4)\n    show(-7 / 2)\n    show(-7 % 2)\n    show(2 ** 10)\n    show(i64.((6 & 3) | (8 ^ 1)))\n    show(i64.(!5u8))\n    show(i64.(1 << 4))\n    show(i64.(-8i8 >> 1i8))\n    show(i64.(248u8 >> 1u8))\n    show(i64.lossy(300u32 * 300u32))\n    show(i64.lossy(u8.lossy(300u32)))\n}",
        "3\n-3\n-1\n1024\n11\n250\n16\n-4\n124\n90000\n44\n",
    );
}

#[test]
fn control_flow_and_calls_run() {
    both_write(
        "fib(n int) int => if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\npub main() {\n    mut sum := 0\n    mut index := 0\n    for index < 10 {\n        index += 1\n        if index == 3 {\n            continue\n        }\n        if index > 8 && sum > 0 {\n            break\n        }\n        sum += match index {\n            1 => 100,\n            _ => index,\n        }\n    }\n    show(i64.(sum))\n    show(i64.(fib(15)))\n}",
        "132\n610\n",
    );
}

#[test]
fn floats_bools_and_characters_are_compared() {
    both_write(
        "yes(value bool) {\n    show(if value { 1i64 } else { 0i64 })\n}\npub main() {\n    half := 1.0 / 2.0\n    yes(half + 0.25 == 0.75)\n    yes(half < 0.25)\n    nan := 0.0 / 0.0\n    yes(nan != nan)\n    yes('a' < 'b')\n    yes(!(true && false))\n}",
        "1\n0\n1\n1\n1\n",
    );
}

#[test]
fn a_failed_check_ends_the_process() {
    for body in [
        "mut a := 200u8\n    a += 100u8",
        "mut zero := 0\n    _ := 1 / zero",
        "mut low := -128i8\n    _ := -low",
    ] {
        let source =
            format!("{PRELUDE}pub main() {{\n    put(\"a\", 1)\n    {body}\n    put(\"b\", 1)\n}}");
        let ran = native(&source);
        assert_eq!((&*ran.output, ran.status), ("a", Some(101)), "{source}");
    }
}

#[test]
fn structs_are_made_read_and_written() {
    both_write(
        "struct Point(x int, y int)
struct Line(from Point, to Point, visible bool)
Point::{
    sum(&this) int => this.x + this.y
    shift(&mut this, by int) {
        this.x += by
    }
}
swapped(point Point) Point => Point(x: point.y, y: point.x)
pub main() {
    mut point := Point(x: 1, y: 2)
    point = Point(x: point.y, y: point.x)
    show(i64.(point.x * 10 + point.y))
    point.shift(5)
    show(i64.(point.sum()))
    mut line := Line(from: point, to: swapped(Point(x: 8, y: 7)), visible: true)
    line.to.x += 100
    show(i64.(line.from.x))
    show(i64.(line.to.x))
    show(i64.(line.to.y))
    show(if line.visible { 1i64 } else { 0i64 })
}",
        "21\n8\n7\n107\n8\n1\n",
    );
}

#[test]
fn references_reach_the_value_they_borrow() {
    both_write(
        "struct Pair(small u8, big u64)
bump(value &mut u64) {
    *value += 1u64
}
big(pair &Pair) &u64 => &pair.big
pub main() {
    mut pair := Pair(small: 3, big: 40u64)
    bump(&mut pair.big)
    borrowed := &pair
    show(i64.lossy(*big(borrowed)))
    show(i64.(borrowed.small))
}",
        "41\n3\n",
    );
}

#[test]
fn enums_are_made_and_matched() {
    both_write(
        "enum Shape (Empty, Circle(int), Rect(w int, h int))
area(shape &Shape) int => match shape {
    .Empty => 0,
    .Circle(r) => *r * *r * 3,
    .Rect(w:, h:) => *w * *h,
}
enum Inner (A(bool), B)
enum Outer (One(Inner), Two)
code(outer Outer) int => match outer {
    .One(.A(true)) => 1,
    .One(.A(false)) => 2,
    .One(.B) => 3,
    .Two => 4,
}
struct Held(shape Shape, mark u8)
pub main() {
    show(i64.(area(&Shape.Empty)))
    show(i64.(area(&Shape.Circle(2))))
    held := Held(shape: Shape.Rect(w: 2, h: 3), mark: 9u8)
    show(i64.(area(&held.shape)))
    show(i64.(held.mark))
    show(i64.(code(Outer.One(Inner.A(false))) * 10 + code(Outer.Two)))
    mut shape := Shape.Circle(1)
    shape = Shape.Rect(w: 4, h: 5)
    show(i64.(area(&shape)))
}",
        "0\n12\n6\n9\n24\n20\n",
    );
}

#[test]
fn options_and_the_question_mark_run() {
    both_write(
        "half(n int) ?int => if n % 2 == 0 { .Some(n / 2) } else { .None }
quarter(n int) ?int => half(half(n)?)
or(value ?int, other int) int => match value {
    .Some(it) => it,
    .None => other,
}
pub main() {
    show(i64.(or(quarter(12), -1)))
    show(i64.(or(quarter(6), -1)))
}",
        "3\n-1\n",
    );
}

#[test]
fn text_is_passed_measured_and_matched() {
    both_write(
        "code(name &str) int => match name {
    \"\" => 0,
    \"ab\" => 1,
    \"abc\" => 2,
    _ => 3,
}
pub main() {
    name := \"abc\"
    show(i64.lossy(name.len()))
    show(i64.(code(name)))
    show(i64.(code(\"\") + code(\"ab\") * 10 + code(\"abd\") * 100))
    put(&*name, name.len())
    put(\"\\n\", 1)
    show(i64.(unsafe { Ptr<u8>.(name).add(1uint).read() }))
}",
        "3\n2\n310\nabc\n98\n",
    );
}

#[test]
fn println_writes_what_has_a_display() {
    both_end(
        "pub main() {
    print(\"a\")
    println(\"héllo\")
    println(0)
    println(-1203)
    println(-9223372036854775807i64 - 1i64)
    println(340282366920938463463374607431768211455u128)
    println(true)
    text := \"borrowed\"
    println(&text)
    eprintln(7)
}",
        "ahéllo\n0\n-1203\n-9223372036854775808\n340282366920938463463374607431768211455\ntrue\nborrowed\n",
        "7\n",
        0,
    );
}

#[test]
fn a_type_of_the_program_is_printed_through_its_display() {
    both_end(
        "import std.fmt.{Display, Formatter, FmtError}
struct Point(x int, y int)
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
    println(Point(x: 1, y: -2))
}",
        "(1, -2)\n",
        "",
        0,
    );
}

#[test]
fn a_call_through_an_object_runs_the_method_of_the_value() {
    both_end(
        "trait Shape {
    area(&this) int
    name(&this) int => 7
}
struct Square(side int)
Square::impl Shape area(&this) int => this.side * this.side
struct Line(length int)
Line::impl Shape {
    area(&this) int => 0
    name(&this) int => this.length
}
struct Held&(shape &dyn Shape, mark int)
draw(shape &dyn Shape) int => shape.area() * 100 + shape.name()
same(square &Square) &dyn Shape => square
pub main() {
    square := Square(side: 3)
    println(draw(&square))
    println(draw(&Line(length: 5)))
    println(same(&square).area())
    held := Held(shape: &square, mark: 1)
    println(held.shape.name() + held.mark)
}",
        "907\n5\n9\n8\n",
        "",
        0,
    );
}

#[test]
fn an_object_changes_its_value_and_keeps_its_table_when_upcast() {
    both_end(
        "trait Named {
    id(&this) int
}
trait Animal: Named {
    bump(&mut this)
}
struct Dog(tag int)
Dog::impl Named id(&this) int => this.tag
Dog::impl Animal bump(&mut this) {
    this.tag += 1
}
twice(animal &mut dyn Animal) {
    animal.bump()
    animal.bump()
}
id(named &dyn Named) int => named.id()
up(animal &dyn Animal) int => id(animal)
pub main() {
    mut dog := Dog(tag: 3)
    twice(&mut dog)
    println(up(&dog))
}",
        "5\n",
        "",
        0,
    );
}

#[test]
fn a_panic_of_std_writes_its_message() {
    both_end(
        "import std.panic.panic\npub main() {\n    println(\"a\")\n    panic(\"boom\")\n}",
        "a\n",
        "boom\n",
        101,
    );
}

#[test]
fn the_result_of_main_is_reported() {
    both_end(
        "pub main() Res<none, int> {\n    println(\"a\")\n    return .Ok\n}",
        "a\n",
        "",
        0,
    );
    both_end(
        "pub main() Res<none, int> {\n    println(\"a\")\n    return .Err(3)\n}",
        "a\n",
        "3\n",
        1,
    );
}

#[test]
fn what_is_not_built_is_an_error() {
    let source = "pub main() {\n    text := 5.toString()\n    println(&text)\n}";
    let (compiler, krate) = compiled(source);
    let directory = directory();
    let result = compiler.emit_main(krate, &directory.join("program.o"));
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        matches!(result, Some(Err(llvm::CodegenError::NotSupported(_)))),
        "{result:?}"
    );
}
