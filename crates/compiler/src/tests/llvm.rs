//! The LLVM backend (slice 5): a program runs as an executable and writes what the interpreter writes.

use std::process::Command;

use interpreter::RunError;
use vocab::{PointerWidth, Target};

use super::differential::native::{Run, build_and_run, directory};
use super::printing::compiled;
use crate::{Compiler, MemoryFileSystem, Mode, Optimization};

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

/// Builds the executable of `source` and runs it.
#[track_caller]
fn native(source: &str) -> Run {
    let (compiler, krate) = compiled(source);
    assert!(
        compiler.faults().is_empty(),
        "{:?}\n{source}",
        compiler.faults()
    );
    let concrete = compiler
        .crate_data(krate)
        .and_then(|data| data.concrete.as_ref())
        .expect("a `main`");
    build_and_run(llvm::Program {
        program: &concrete.program,
        layouts: &concrete.layouts,
        crates: compiler.crates(),
        target: compiler.target,
        show_result: false,
    })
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
fn memory_of_the_heap_is_written_and_read() {
    both_end(
        "import std.mem.{malloc, realloc, free}
import std.ffi.CSize
pub main() {
    unsafe {
        words := malloc(CSize.(2 * sizeOf<u32>())).cast<u32>()
        words.write(3)
        words.add(1).write(40)
        more := realloc(words.cast<u8>(), CSize.(64)).cast<u32>()
        more.add(15).write(100)
        println(more.read() + more.add(1).read() + more.add(15).read())
        free(more.cast<u8>())
    }
}",
        "143\n",
        "",
        0,
    );
}

#[test]
fn a_growable_array_grows_is_indexed_and_lent() {
    both_end(
        "struct Point(x int, y int)
fill(xs &mut [dyn]int) {
    mut i := 0
    for i < 20 {
        xs.push(i * i)
        i += 1
    }
}
total(xs &[dyn]int) int {
    mut sum := 0
    mut i := 0uint
    for i < xs.len() {
        sum += xs[i]
        i += 1
    }
    sum
}
pub main() {
    mut xs := [dyn]int.()
    fill(&mut xs)
    println(total(&xs))
    xs[0] += 7
    println(xs[0] + xs[19])
    mut points := [dyn]Point.()
    points.push(Point(x: 1, y: 2))
    points[0].y = 7
    if points.pop() is Some(point) {
        println(point.x * 10 + point.y)
    }
    mut rows := [dyn][dyn]int.()
    rows.push([dyn]int.())
    rows[0].push(5)
    println(rows[0][0])
    println(points.pop() is None)
}",
        "2470\n368\n17\n5\ntrue\n",
        "",
        0,
    );
}

#[test]
fn what_is_dropped_is_dropped_in_the_order_of_the_interpreter() {
    both_end(
        "struct Loud(n int)
Loud::impl Drop {
    drop(&mut this) { println(this.n) }
}
struct Duo(left Loud, right Loud)
enum Slot (Full(Loud), Empty)
make(n int) Loud => Loud(n: n)
take(value Loud) {}
maybe(flag bool) {
    value := make(1)
    if flag {
        take(value)
    }
    println(10)
}
pub main() {
    maybe(true)
    maybe(false)
    mut kept := make(2)
    kept = make(3)
    duo := Duo(left: make(4), right: make(5))
    slot := Slot.Full(make(6))
    empty := Slot.Empty
    mut list := [dyn]Loud.()
    list.push(make(7))
    list.push(make(8))
    fixed := []Loud.(list)
    mut rows := [dyn][dyn]Loud.()
    mut row := [dyn]Loud.()
    row.push(make(9))
    rows.push(row)
    println(0)
}",
        "1\n10\n10\n1\n2\n0\n9\n7\n8\n6\n4\n5\n3\n",
        "",
        0,
    );
}

#[test]
fn owned_text_is_built_borrowed_and_matched() {
    both_end(
        "struct P(x int)
P::impl Display {
    fmt(&this, f &mut Formatter&) Res<none, FmtError> {
        f.write(\"P \")?
        this.x.fmt(f)
    }
}
show(text &str) { println(text) }
pub main() {
    mut builder := StringBuilder.()
    builder.pushStr(\"a long enough text to grow \")
    builder.push('é')
    builder.push('😀')
    owned := str.(builder)
    show(&owned)
    println(owned.len())
    text := P(x: 4).displayStr()
    println(&text)
    println(match &text {
        \"P 4\" => 1,
        _ => 0,
    })
    empty := []u8.([dyn]u8.())
}",
        "a long enough text to grow é😀\n33\nP 4\n1\n",
        "",
        0,
    );
}

#[test]
fn an_index_past_the_end_panics() {
    both_end(
        "pub main() {
    mut xs := [dyn]int.()
    xs.push(1)
    println(xs[0])
    println(xs[1])
}",
        "1\n",
        "index out of range\n",
        101,
    );
}

#[test]
fn what_is_not_built_is_an_error() {
    let source = "pub main() {}";
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    let target = Target {
        pointer_width: PointerWidth::Bits32,
        ..Target::default()
    };
    let mut compiler = Compiler::new(Mode::Normal).with_target(target);
    compiler.load_standard().expect("std");
    let krate = compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiled");
    let directory = directory();
    let result = compiler.emit_main(krate, Optimization::None, &directory.join("program.o"));
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        matches!(result, Some(Err(llvm::CodegenError::NotSupported(_)))),
        "{result:?}"
    );
}

/// `Noisy` says when it is dropped.
const NOISY: &str = "struct Noisy(id int)\nNoisy::impl Drop drop(&mut this) { println(this.id) }\nmake(id int) Noisy => Noisy(id: id)\ntake(value Noisy) {}\nboom(x u8) u8 => x + 1\n";

/// `Bomb` panics when it is dropped.
const BOMB: &str =
    "struct Bomb(inside Noisy)\nBomb::impl Drop drop(&mut this) { _ := boom(255u8) }\n";

/// `Fuse` says when it is dropped, and the one numbered 2 then panics.
const FUSE: &str = "struct Fuse(id int)\nFuse::impl Drop drop(&mut this) {\n    println(this.id)\n    if this.id == 2 {\n        _ := boom(255u8)\n    }\n}\n";

const OVERFLOWED: &str = "panic: arithmetic overflow\n";

/// The executable drops in the order of the interpreter on its way out of a failed check, which says more
/// than the interpreter does.
#[track_caller]
fn both_unwind(body: &str, drops: &[i64], errors: &str, status: i32) {
    let source = format!("{NOISY}{body}");
    let drops: String = drops.iter().map(|line| format!("{line}\n")).collect();
    let (compiler, krate) = compiled(&source);
    assert!(
        compiler.faults().is_empty(),
        "{:?}\n{source}",
        compiler.faults()
    );
    let mut output = Vec::new();
    let _ = compiler.run_main(krate, &mut output, &mut Vec::new());
    assert_eq!(
        String::from_utf8_lossy(&output),
        drops,
        "interpreted\n{source}"
    );
    let expected = Run::new(drops.as_bytes(), errors.as_bytes(), Some(status));
    assert_eq!(native(&source), expected, "compiled\n{source}");
}

#[test]
fn a_failed_check_drops_the_locals_of_every_call() {
    both_unwind(
        "f(p Noisy) {\n    c := make(3)\n    boom(255u8)\n    println(0)\n}\npub main() {\n    a := make(1)\n    b := make(2)\n    f(make(4))\n    println(0)\n}",
        &[3, 4, 2, 1],
        OVERFLOWED,
        101,
    );
}

#[test]
fn what_is_not_declared_or_is_moved_is_not_dropped_twice() {
    both_unwind(
        "pub main() {\n    a := make(1)\n    boom(255u8)\n    b := make(2)\n}",
        &[1],
        OVERFLOWED,
        101,
    );
    for flag in ["true", "false"] {
        both_unwind(
            &format!(
                "f(c bool) {{\n    a := make(1)\n    if c {{\n        take(a)\n    }}\n    _ := boom(255u8)\n}}\npub main() {{\n    f({flag})\n}}"
            ),
            &[1],
            OVERFLOWED,
            101,
        );
    }
}

#[test]
fn a_panic_of_std_and_an_index_past_the_end_drop_what_is_live() {
    both_unwind(
        "pub main() {\n    a := make(1)\n    panic(\"broken\")\n}",
        &[1],
        "broken\n",
        101,
    );
    both_unwind(
        "pub main() {\n    mut all := [dyn]Noisy.()\n    all.push(make(1))\n    all.push(make(2))\n    x := all[5].id\n}",
        &[1, 2],
        "index out of range\n",
        101,
    );
}

#[test]
fn a_panic_leaves_a_call_through_an_object() {
    both_unwind(
        "trait Shape {\n    area(&this) int\n}\nstruct Bad(n u8)\nBad::impl Shape area(&this) int => int.(boom(this.n))\ndraw(shape &dyn Shape) int {\n    held := make(2)\n    shape.area()\n}\npub main() {\n    a := make(1)\n    println(draw(&Bad(n: 255u8)))\n}",
        &[2, 1],
        OVERFLOWED,
        101,
    );
}

#[test]
fn a_panic_in_a_drop_drops_the_rest() {
    both_unwind(
        &format!(
            "{BOMB}pub main() {{\n    a := make(1)\n    bomb := Bomb(inside: make(2))\n    println(0)\n}}"
        ),
        &[0, 2, 1],
        OVERFLOWED,
        101,
    );
    both_unwind(
        &format!(
            "{FUSE}struct Three(first Fuse, second Fuse, third Fuse)\npub main() {{\n    a := make(9)\n    three := Three(first: Fuse(id: 1), second: Fuse(id: 2), third: Fuse(id: 3))\n}}"
        ),
        &[1, 2, 3, 9],
        OVERFLOWED,
        101,
    );
    both_unwind(
        &format!(
            "{FUSE}pub main() {{\n    a := make(9)\n    mut all := [dyn]Fuse.()\n    all.push(Fuse(id: 1))\n    all.push(Fuse(id: 2))\n    all.push(Fuse(id: 3))\n}}"
        ),
        &[1, 2, 3, 9],
        OVERFLOWED,
        101,
    );
}

#[test]
fn a_panic_in_a_drop_while_unwinding_aborts() {
    both_unwind(
        &format!(
            "{BOMB}pub main() {{\n    a := make(1)\n    bomb := Bomb(inside: make(2))\n    panic(\"first\")\n}}"
        ),
        &[],
        &format!("first\n{OVERFLOWED}"),
        134,
    );
}

/// The LLVM code of the program that runs the `main` of `source`.
#[track_caller]
fn code_of(source: &str, optimization: Optimization) -> String {
    let (compiler, krate) = compiled(source);
    assert!(
        compiler.faults().is_empty(),
        "{:?}\n{source}",
        compiler.faults()
    );
    compiler
        .llvm_code(krate, optimization)
        .expect("a `main`")
        .expect("LLVM code")
}

/// The LLVM code of the function `name` in `code`.
#[track_caller]
fn function<'a>(code: &'a str, name: &str) -> &'a str {
    let start = code
        .find(&format!("@{name}("))
        .unwrap_or_else(|| panic!("{name}\n{code}"));
    let length = code[start..].find("\n}\n").unwrap_or(code.len() - start);
    &code[start..start + length]
}

#[test]
fn a_struct_and_its_constants_are_written_where_they_go() {
    let code = code_of(
        "struct P(x int, y int)\npub main() {\n    p := P(x: 1, y: 2)\n    q := p\n    println(q.x + q.y)\n}",
        Optimization::None,
    );
    let main = function(&code, "sol.main");
    for temporary in ["%made", "%constant"] {
        assert!(!main.contains(temporary), "{temporary}\n{main}");
    }
}

#[test]
fn a_struct_that_reads_what_it_replaces_is_made_beside_it() {
    let (output, _) = super::printing::streams(
        "struct P(x int, y int)\npub main() {\n    mut p := P(x: 1, y: 2)\n    p = P(x: p.y, y: p.x)\n    println(p.x)\n    println(p.y)\n    mut a := [1, 2]\n    a = [a[1], a[0]]\n    println(a[0])\n    println(a[1])\n}",
    );
    assert_eq!(output, "2\n1\n2\n1\n");
}

#[test]
fn the_llvm_code_of_a_program_is_printed() {
    let code = code_of("pub main() {\n    println(1)\n}", Optimization::None);
    for part in [
        "define i32 @main(i32 %0, ptr %1)",
        "define internal i1 @sol.",
    ] {
        assert!(code.contains(part), "{part}\n{code}");
    }
}

#[test]
fn a_text_is_in_the_llvm_code_once() {
    let source = "pub main() {\n    mut a := 1u8\n    a += 1u8\n    a += 1u8\n    println(\"said twice\")\n    println(\"said twice\")\n}";
    let code = code_of(source, Optimization::None);
    for text in [r#"c"panic: arithmetic overflow\0A""#, r#"c"said twice""#] {
        assert_eq!(code.matches(text).count(), 1, "{text}\n{code}");
    }
}

#[track_caller]
fn defines(code: &str, names: &[&str]) {
    for name in names {
        assert!(code.contains(name), "{name}\n{code}");
    }
}

#[test]
fn the_llvm_code_has_the_names_of_the_program() {
    let code = code_of(
        "pub main() {\n    println(\"hello world\")\n}",
        Optimization::None,
    );
    defines(
        &code,
        &[
            "define internal i1 @sol.main(",
            r#"define internal i1 @"sol.println<&str>"("#,
            r#"define internal i1 @"sol.emit<&str>"("#,
            "define internal i1 @sol.Formatter.make(ptr ",
            "define internal { i1, i8 } @sol.Formatter.write(",
            "define internal { i1, i8 } @sol.str.Display.fmt(",
            "define internal { i1, i8 } @sol.Console.Sink.write(",
            "@text.hello_world =",
            "@text.newline =",
            "@vtable.Console.Sink =",
            // a local, and a block of the MIR
            "%into = alloca",
            "bb0:",
        ],
    );
}

#[test]
fn methods_defaults_drops_and_nested_functions_have_names() {
    let code = code_of(
        "two() int => 2\npick<T>(value T, times int = two()) int => times\nstruct Lamp(number int)::{\n    lit(&this, times int) int => this.number * times\n    impl Drop drop(&mut this) { println(this.number) }\n}\nint::twice(this) int => this * 2\npub main() {\n    inner(n int) int => n\n    lamp := Lamp(number: 1)\n    println(lamp.lit(pick(1)) + inner(3).twice())\n}",
        Optimization::None,
    );
    defines(
        &code,
        &[
            "@sol.Lamp.lit(",
            r#"@"sol.pick.default1<int>"("#,
            "@sol.Lamp.Drop.drop(",
            r#"@"sol.Drop<Lamp>"("#,
            "@sol.int.twice(",
            "@sol.main.inner(",
        ],
    );
}

#[test]
fn functions_of_one_name_stay_apart() {
    both_end(
        "struct A(x int)::{ show(&this) int => 1 }\nstruct B(x int)::{ show(&this) int => 2 }\nstruct pow(x int)::{ s64(&this) int => 3 }\npanic1() int => 4\npub main() {\n    base := 2i64\n    println(A(x: 0).show())\n    println(B(x: 0).show())\n    println(pow(x: 0).s64())\n    println(base ** 3i64)\n    println(panic1())\n}",
        "1\n2\n3\n8\n4\n",
        "",
        0,
    );
}

#[test]
fn optimized_code_calls_only_what_is_left_to_do() {
    // not `println`, whose buffer stays
    let source = format!("{PRELUDE}pub main() {{\n    put(\"hello world\\n\", 12)\n}}");
    assert!(code_of(&source, Optimization::None).contains("alloca"));

    let code = code_of(&source, Optimization::Full);
    assert!(!code.contains("alloca"), "{code}");
    assert!(!code.contains("@sol."), "{code}");
    assert_eq!(code.matches("call i64 @write").count(), 1, "{code}");
}

#[test]
fn small_values_are_passed_and_returned_directly() {
    let code = code_of(
        "struct Pair(a int, b u8)\nstruct Three(a int, b int, c int)\nstruct Holder&(text &str)\nadd(a int, b u8) int => a + int.(b)\npair(p Pair) Pair => p\nthree(t Three) Three => t\nfirst(h Holder&) int => 1\nnothing(a none) {}\npub main() {\n    println(add(1, 2u8))\n    println(pair(Pair(a: 1, b: 2u8)).a)\n    println(three(Three(a: 1, b: 2, c: 3)).c)\n    println(first(Holder(text: \"held\")))\n    println(\"text\")\n}",
        Optimization::None,
    );
    defines(
        &code,
        &[
            "define internal { i1, i64 } @sol.add(i64 %a, i8 %b)",
            "define internal { i1, i64, i64 } @sol.pair(i64 %p.0, i64 %p.1)",
            "define internal { i1, i64 } @sol.first(ptr %h.0, i64 %h.1)",
            // more than two words stay in memory
            "define internal i1 @sol.three(ptr noalias %_0, ptr noalias %t)",
            r#"define internal i1 @"sol.println<&str>"(ptr noalias readonly %value.0, i64 %value.1)"#,
            "define internal i1 @sol.main()",
        ],
    );
}

#[test]
fn values_of_every_size_arrive_whole() {
    let (mut items, mut main, mut expected) = (String::new(), String::new(), String::new());
    for bytes in [1, 2, 3, 4, 5, 7, 8, 9, 12, 15, 16, 17, 24] {
        let list = |part: &dyn Fn(usize) -> String| (0..bytes).map(part).collect::<Vec<_>>();
        let fields = list(&|at| format!("f{at} u8")).join(", ");
        let values = list(&|at| format!("f{at}: {}u8", at * 7 + 1)).join(", ");
        items += &format!(
            "struct Bytes{bytes}({fields})\npass{bytes}(before int, value Bytes{bytes}, after int) Bytes{bytes} {{\n    println(before + after)\n    value\n}}\n"
        );
        main += &format!("    same{bytes} := pass{bytes}(1, Bytes{bytes}({values}), {bytes})\n");
        main += &list(&|at| format!("    println(same{bytes}.f{at})\n")).concat();
        expected += &format!("{}\n", bytes + 1);
        expected += &list(&|at| format!("{}\n", at * 7 + 1)).concat();
    }
    both_end(&format!("{items}pub main() {{\n{main}}}"), &expected, "", 0);
}

#[test]
fn small_values_go_through_an_object() {
    both_end(
        "struct Pair(a int, b u8)\nstruct Three(a int, b int, c int)\ntrait Shape {\n    pair(&this, by Pair, text &str) Pair\n    three(&this, by Three) Three\n    small(&this, by u8) ?int\n}\nstruct Square(side int)\nSquare::impl Shape {\n    pair(&this, by Pair, text &str) Pair {\n        println(text)\n        Pair(a: this.side * by.a, b: by.b)\n    }\n    three(&this, by Three) Three => Three(a: by.c, b: this.side, c: by.a)\n    small(&this, by u8) ?int => Some(this.side + int.(by))\n}\nuse(shape &dyn Shape) {\n    pair := shape.pair(Pair(a: 5, b: 7u8), \"through\")\n    println(pair.a)\n    println(pair.b)\n    three := shape.three(Three(a: 1, b: 2, c: 3))\n    println(three.a)\n    println(three.b)\n    println(three.c)\n    match shape.small(4u8) {\n        Some(x) => println(x)\n        None => println(\"none\")\n    }\n}\npub main() {\n    use(&Square(side: 3))\n}",
        "through\n15\n7\n3\n3\n1\n7\n",
        "",
        0,
    );
}

#[test]
fn llvm_knows_what_a_function_does_with_its_pointers() {
    let code = code_of(
        "import std.ffi.Ptr\nstruct Three(a int, b int, c int)\ntrait Shape {\n    grow(&mut this, by &int)\n}\ngrowBy(shape &mut dyn Shape, by &int) { shape.grow(by) }\nThree::impl Shape grow(&mut this, by &int) { this.a += *by }\nread(value &int) int => *value\nwrite(value &mut int) { *value = 1 }\nlength(text &str) uint => text.len()\nturn(value Three) Three => value\nraw(pointer Ptr<u8>) {}\npub main() {\n    mut number := 2\n    write(&mut number)\n    mut three := turn(Three(a: read(&number), b: 2, c: 3))\n    growBy(&mut three, &number)\n    println(three.a)\n    println(length(\"text\"))\n    println(3 ** number)\n    raw(Ptr<u8>.(\"text\"))\n}",
        Optimization::None,
    );
    defines(
        &code,
        &[
            "@sol.read(ptr noalias readonly %value)",
            "@sol.write(ptr noalias %value)",
            "@sol.length(ptr noalias readonly %text.0, i64 %text.1)",
            // the memory of a large value is only for this call
            "@sol.turn(ptr noalias %_0, ptr noalias %value)",
            "@sol.Three.Shape.grow(ptr noalias %this, ptr noalias readonly %by)",
            // the second word of an object is its table, and a `Ptr` promises nothing
            "@sol.growBy(ptr noalias %shape.0, ptr %shape.1, ptr noalias readonly %by)",
            "@sol.raw(ptr %pointer)",
            "nounwind",
        ],
    );
    let written = code.lines().filter(|line| {
        line.starts_with("define ") || (line.starts_with("declare ") && !line.contains("@llvm."))
    });
    for line in written {
        assert!(line.contains(" #"), "no attributes: {line}");
    }
}

#[test]
fn a_value_that_is_borrowed_again_is_read_again() {
    both_end(
        "struct Pair(a int, b int)\nbump(value &mut int) &mut int {\n    *value += 1\n    value\n}\nboth(first &int, second &int) int => *first * 10 + *second\nmove(from &Pair, into &mut Pair) int {\n    before := into.a\n    into.a = from.b\n    before * 100 + into.a * 10 + from.b\n}\npub main() {\n    mut n := 1\n    m := bump(bump(&mut n))\n    *m += 1\n    println(n)\n    println(both(&n, &n))\n    mut pair := Pair(a: 5, b: 6)\n    println(move(&Pair(a: 7, b: 8), &mut pair))\n    println(pair.a)\n    *bump(&mut pair.b) += pair.a\n    println(pair.b)\n}",
        "4\n44\n588\n8\n15\n",
        "",
        0,
    );
}

#[test]
fn the_assembly_of_a_program_is_printed() {
    let (compiler, krate) = compiled("pub main() {\n    println(1)\n}");
    let assembly = compiler
        .assembly(krate, Optimization::None)
        .expect("a `main`")
        .expect("assembly");
    for part in ["\nmain:", "\tretq"] {
        assert!(assembly.contains(part), "{part}\n{assembly}");
    }
}

#[test]
fn copies_have_the_alignment_of_their_type() {
    let code = code_of(
        "struct Bytes(a u8, b u8, c u8)\nstruct Three(a int, b int, c int)\nstruct Wide(small u8, large i128)\nbytes(from Bytes) Bytes => from\nthree(value Three) Three => value\nwide(value Wide) Wide => value\npub main() {\n    println(three(Three(a: 1, b: 2, c: 3)).a)\n    println(bytes(Bytes(a: 1, b: 2, c: 3)).a)\n    println(wide(Wide(small: 1, large: 2)).small)\n}",
        Optimization::None,
    );
    defines(
        &code,
        &[
            "memmove.p0.p0.i64(ptr align 8 %_0, ptr align 8 %value, i64 24,",
            "memmove.p0.p0.i64(ptr align 16 %_0, ptr align 16 %value, i64 32,",
        ],
    );
    // what is as large as a word and has its alignment
    for line in code
        .lines()
        .filter(|line| line.contains("call void @llvm.memmove"))
    {
        let word = ["i64 8,", "i64 16,", "i64 24,", "i64 32,"];
        if word.iter().any(|size| line.contains(size)) {
            assert!(!line.contains("align 1 "), "{line}\n{code}");
        }
    }
}

#[test]
fn values_of_sixteen_bytes_are_copied_where_they_are() {
    both_end(
        "struct Wide(small u8, large i128)\nstruct Around(first u8, wide Wide, last u8)\nenum Held(Small(u8), Large(u8, i128))\nheld(value Held) i128 => match value {\n    Held.Small(small) => i128.(small)\n    Held.Large(_, large) => large\n}\nmaybe(value i128) ?i128 => Some(value)\npub main() {\n    around := Around(first: 1, wide: Wide(small: 2, large: 3), last: 4)\n    again := around.wide\n    println(again.large)\n    println(held(Held.Large(9, 5)))\n    println(held(Held.Small(6)))\n    mut all := [dyn]Wide.()\n    all.push(Wide(small: 1, large: 7))\n    all.push(Wide(small: 2, large: 8))\n    println(all[1].large)\n    match maybe(10) {\n        Some(x) => println(x)\n        None => println(0)\n    }\n}",
        "3\n5\n6\n8\n10\n",
        "",
        0,
    );
}

#[test]
fn llvm_knows_when_memory_is_in_use() {
    let code = code_of(
        // the swap is made beside `third`, as it reads what it replaces
        "struct Three(a int, b int, c int)\nmake(a int) Three => Three(a: a, b: 2, c: 3)\npub main() {\n    {\n        first := make(1)\n        println(first.a)\n    }\n    {\n        second := make(2)\n        println(second.b)\n    }\n    mut third := make(3)\n    third = Three(a: third.b, b: third.a, c: 3)\n    println(third.a)\n}",
        Optimization::None,
    );
    for memory in ["%first", "%second", "%result", "%made"] {
        for marker in ["start", "end"] {
            let call = format!("call void @llvm.lifetime.{marker}.p0(ptr {memory})");
            assert!(code.contains(&call), "{call}\n{code}");
        }
    }
}

#[test]
fn a_name_that_may_not_have_begun_is_not_marked() {
    let source = "maybe(n int) ?int => if n > 0 { Some(n) } else { None }\npub main() {\n    mut n := 3\n    for n > -2 {\n        if maybe(n) is Some(found) && found > 1 { println(found) } else { println(0) }\n        n -= 1\n    }\n}";
    let code = code_of(source, Optimization::None);
    assert!(code.contains("%found = alloca"), "{code}");
    assert!(!code.contains(".p0(ptr %found)"), "{code}");
    both_end(source, "3\n2\n0\n0\n0\n", "", 0);
}

#[test]
fn a_distinct_type_without_a_value_is_made() {
    both_end(
        "type Stopped := distinct none\nStopped::{ pub This.() => This.(()) }\ntry(n int) Res<int, Stopped> => if n > 0 { Ok(n) } else { Err(Stopped.()) }\npub main() {\n    match try(0) {\n        Ok(n) => println(n)\n        Err(_) => println(\"stopped\")\n    }\n}",
        "stopped\n",
        "",
        0,
    );
}

/// Runs the executable of `source` with a `write` that takes at most `most` bytes and puts each call in brackets.
#[track_caller]
fn each_write(source: &str, optimization: Optimization, most: usize) -> String {
    let (compiler, krate) = compiled(source);
    let directory = directory();
    let (object, executable) = (directory.join("program.o"), directory.join("program"));
    let replaced = directory.join("write.c");
    let code = format!(
        "#include <sys/syscall.h>\n#include <unistd.h>\nssize_t write(int file, const void *text, size_t length) {{\n    size_t taken = length < {most} ? length : {most};\n    syscall(SYS_write, file, \"[\", 1);\n    syscall(SYS_write, file, text, taken);\n    syscall(SYS_write, file, \"]\", 1);\n    return taken;\n}}\n"
    );
    std::fs::write(&replaced, code).expect("written");
    compiler
        .emit_main(krate, optimization, &object)
        .expect("a `main`")
        .expect("an object file");
    let linked = Command::new("cc")
        .args([&object, &replaced])
        .args(crate::executable::write_runtime(&object).expect("written"))
        .arg("-o")
        .arg(&executable)
        .arg("-lm")
        .status()
        .expect("`cc` runs");
    assert!(linked.success(), "linking failed");
    let run = Command::new(&executable).output().expect("it runs");
    let _ = std::fs::remove_dir_all(&directory);
    String::from_utf8_lossy(&run.stdout).into_owned()
}

#[test]
fn a_line_is_one_write_of_the_executable_and_a_short_one_goes_on() {
    let source = "pub main() {\n    println(\"hello world\")\n    println(-12345)\n}";
    for optimization in [Optimization::None, Optimization::Full] {
        let whole = each_write(source, optimization, 1000);
        assert_eq!(whole, "[hello world\n][-12345\n]");
        let short = each_write(source, optimization, 4);
        assert_eq!(short, "[hell][o wo][rld\n][-123][45\n]");
    }
}

#[test]
fn the_executable_of_a_program_is_linked_where_it_is_asked_for() {
    let (compiler, krate) = compiled("pub main() { println(\"linked\") }");
    for optimization in [Optimization::None, Optimization::Full] {
        let directory = directory();
        let executable = directory.join("program");
        compiler
            .build_executable(krate, optimization, &executable)
            .expect("a `main`")
            .expect("built");
        let run = Command::new(&executable).output().expect("it runs");
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(String::from_utf8_lossy(&run.stdout), "linked\n");
    }
}

#[test]
fn the_code_and_the_assembly_from_one_module_are_those_of_each_alone() {
    let (compiler, krate) = compiled("pub main() {\n    x := 3\n    println(x * 2)\n}");
    for optimization in [Optimization::None, Optimization::Full] {
        let texts = compiler
            .llvm_texts(krate, optimization)
            .expect("a `main`")
            .expect("compiled");
        let code = compiler.llvm_code(krate, optimization).unwrap().unwrap();
        let assembly = compiler.assembly(krate, optimization).unwrap().unwrap();
        assert_eq!(texts.code, code, "{optimization:?}");
        assert_eq!(texts.assembly, assembly, "{optimization:?}");
    }
}

#[test]
fn the_linker_is_given_objects_and_compiles_no_c() {
    // the runtime in C is compiled when the compiler is built, not at each link
    let (compiler, krate) = compiled("pub main() {}");
    let directory = directory();
    let arguments = directory.join("arguments");
    let linker = directory.join("linker.sh");
    std::fs::write(
        &linker,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n",
            arguments.display()
        ),
    )
    .expect("written");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&linker, std::fs::Permissions::from_mode(0o755)).expect("runs");

    let result = compiler.build_executable_with(
        krate,
        Optimization::None,
        &directory.join("program"),
        linker.as_os_str(),
    );

    let given = std::fs::read_to_string(&arguments).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    result.expect("a `main`").expect("linked");
    let sources: Vec<_> = given.lines().filter(|it| it.ends_with(".c")).collect();
    assert!(sources.is_empty(), "compiled at the link: {sources:?}");
    assert!(
        given.lines().filter(|it| it.ends_with(".o")).count() >= 2,
        "{given}"
    );
}

#[test]
fn a_linker_that_is_not_there_is_named() {
    let (compiler, krate) = compiled("pub main() {}");
    let directory = directory();
    let result = compiler.build_executable_with(
        krate,
        Optimization::None,
        &directory.join("program"),
        std::ffi::OsStr::new("no-such-linker"),
    );
    let _ = std::fs::remove_dir_all(&directory);
    let error = result.expect("a `main`").expect_err("not linked");
    assert!(
        matches!(error, crate::BuildError::LinkerNotRun { .. }),
        "{error:?}"
    );
}

#[test]
fn an_object_file_that_cannot_be_written_is_named() {
    let (compiler, krate) = compiled("pub main() {}");
    let directory = directory();
    let executable = directory.join("missing").join("program");
    let result = compiler.build_executable(krate, Optimization::None, &executable);
    let _ = std::fs::remove_dir_all(&directory);
    let error = result
        .expect("a `main`")
        .expect_err("not written")
        .to_string();
    assert!(error.contains("missing/program.o"), "{error}");
}

#[test]
fn a_slice_is_indexed_behind_a_written_dereference() {
    both_end(
        "set(s &mut [..]int) { (*s)[0] = 9 }\nfirst(s &[..]int) int => (*s)[0]\npub main() {\n    mut xs := [dyn]int.()\n    xs.push(4)\n    xs.push(5)\n    xs.push(6)\n    set(&mut xs[..])\n    println(first(&xs[..]))\n    s := &xs[..]\n    r := &s\n    println((**r)[1])\n    println((**r).len())\n    t := &(*s)[1..]\n    println(t[0])\n    println(t.len())\n}",
        "9\n5\n3\n5\n2\n",
        "",
        0,
    );
}

#[test]
fn a_shared_slice_is_not_changed_behind_a_written_dereference() {
    let faults = |body: &str| {
        let source = format!("set(s &[..]int) {{ {body} }}\npub main() {{}}");
        let (compiler, _) = super::printing::compiled(&source);
        let faults = compiler.faults().iter();
        faults.map(ToString::to_string).collect::<Vec<_>>()
    };

    assert!(!faults("s[0] = 9").is_empty());
    assert_eq!(faults("(*s)[0] = 9"), faults("s[0] = 9"));
}
