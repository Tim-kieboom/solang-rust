//! `Ptr<T>`, `PtrMut<T>` and `sizeOf<T>()` (GRAMMAR 5.31, docs/PRELUDE.md 8).

use faults::Faultable;
use typeck::TypeFaultTag;

use super::{printing::prints, typeck_items::compiled};
use crate::CompileFault;

#[track_caller]
fn assert_type_fault(source: &str, expected: TypeFaultTag) {
    let (compiler, _) = compiled(source);
    let found: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect();
    assert_eq!(found, [expected], "{source}");
}

#[test]
fn a_type_has_a_size() {
    prints(
        "import std.ptr.Ptr\nstruct Pair(a u32, b u32)\nsize<T>() uint => sizeOf<T>()\npub main() {\n    println(sizeOf<u8>())\n    println(sizeOf<Pair>())\n    println(sizeOf<Ptr<u64>>())\n    println(size<u16>())\n    println(size<Pair>() * 2)\n}",
        "1\n8\n8\n2\n16\n",
    );
}

#[test]
fn a_pointer_made_from_a_reference_reads_what_it_refers_to() {
    prints(
        "import std.ptr.Ptr\nstruct Point(x int, y int)\ndeepRead<T>(value &T) T => unsafe { Ptr.from(value).read() }\npub main() {\n    n := 41\n    p := Ptr.from(&n)\n    println(unsafe { p.read() } + 1)\n    point := Point(x: 3, y: 4)\n    same := deepRead(&point)\n    println(same.x * 10 + same.y)\n}",
        "42\n34\n",
    );
}

#[test]
fn a_mutable_pointer_writes_where_it_points() {
    prints(
        "import std.ptr.PtrMut\nstruct Point(x int, y int)\npub main() {\n    mut n := 1\n    p := PtrMut.from(&mut n)\n    unsafe { p.write(5) }\n    println(n)\n    println(unsafe { p.read() })\n    mut point := Point(x: 1, y: 2)\n    unsafe { PtrMut.from(&mut point).write(Point(x: 7, y: 8)) }\n    println(point.x * 10 + point.y)\n}",
        "5\n5\n78\n",
    );
}

#[test]
fn adding_to_a_pointer_counts_in_values() {
    prints(
        "import std.ptr.Ptr\nstruct Pair(a u32, b u32)\npub main() {\n    text := Ptr<u8>.(\"abc\")\n    println(unsafe { text.add(1).read() })\n    pair := Pair(a: 3, b: 40)\n    first := Ptr.from(&pair).cast<u32>()\n    println(unsafe { first.read() + first.add(1).read() })\n}",
        "98\n43\n",
    );
}

#[test]
fn a_pointer_is_read_and_written_in_unsafe_only() {
    // GRAMMAR 5.31: making a pointer is safe, using one is not
    assert_type_fault(
        "import std.ptr.Ptr\nf(p Ptr<u8>) u8 => p.read()",
        TypeFaultTag::UnsafeCall,
    );
    assert_type_fault(
        "import std.ptr.PtrMut\nf(p PtrMut<u8>) { p.write(1) }",
        TypeFaultTag::UnsafeCall,
    );
    // and a `Ptr` is only read
    assert_type_fault(
        "import std.ptr.Ptr\nf(p Ptr<u8>) { unsafe { p.write(1) } }",
        TypeFaultTag::UnknownItem,
    );
}

#[test]
fn a_pointer_gives_a_reference_to_what_it_points_at() {
    prints(
        "import std.ptr.{Ptr, PtrMut}\nstruct Point(x int, y int)\npub main() {\n    mut point := Point(x: 1, y: 2)\n    pointer := PtrMut.from(&mut point)\n    unsafe {\n        pointer.asMutIn(&mut point).x = 5\n        println(pointer.asRefIn(&point).x + pointer.asRefIn(&point).y)\n    }\n    println(point.x)\n    n := 9\n    println(unsafe { *Ptr.from(&n).asRefIn(&n) })\n}",
        "7\n5\n9\n",
    );
    assert_type_fault(
        "import std.ptr.Ptr\nf(p Ptr<u8>) u8 => *p.asStatic()",
        TypeFaultTag::UnsafeCall,
    );
}

const BOXED: &str = "struct Count(n int)::{\n    get(&this) int => this.n\n    bump(&mut this) { this.n += 1 }\n}\n";

/// Fields and methods auto-deref through `*T` (GRAMMAR 5.15, O47). `new` of `std` is not written yet, so the
/// program is built but the calls through a pointer are not run.
#[test]
fn fields_and_methods_are_reached_through_an_owned_pointer() {
    prints(
        &format!(
            "{BOXED}enum Tree(Leaf(int), Node(*Tree))\nTree::depth(&this) int => match this {{\n    .Leaf(_) => 0,\n    .Node(inner) => inner.depth() + 1,\n}}\nread(p *Count) int => p.get() + p.n\nchange(mut p *Count, q &mut *Count) {{\n    p.bump()\n    q.bump()\n    p.n = 2\n}}\npub main() {{\n    if false {{\n        mut a := new(Count(n: 1))\n        mut b := new(Count(n: 1))\n        change(a, &mut b)\n        println(read(new(Count(n: 1))))\n    }}\n    println(Tree.Leaf(3).depth())\n}}"
        ),
        "0\n",
    );
}

#[test]
fn an_owned_pointer_is_as_mutable_as_what_it_is_reached_through() {
    for body in [
        "f(p *Count) { p.bump() }",
        "f(p *Count) { p.n = 2 }",
        "f(mut p &*Count) { p.bump() }",
    ] {
        assert_type_fault(&format!("{BOXED}{body}"), TypeFaultTag::AssignToImmutable);
    }
}
