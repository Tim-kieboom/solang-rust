//! Member types (GRAMMAR 2.11): run, and fault.

use collect::CollectFaultTag;
use faults::Faultable;
use interpreter::Value;
use lowering::LowerFaultTag;

use super::interpreter::{returns, run_f};
use super::typeck_items::compiled_for;
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode, Target};

/// The compiler after `source`, whatever it reports.
fn faulty(source: &str) -> Compiler {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/lib.sol", source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");
    compiler
}

const MY_MAP: &str = "struct MyMap(first This.Entry)::{
    struct Entry(key int, value int)::{ sum(&this) int => this.key + this.value }
    get(&this) &This.Entry => &this.first
}
";

#[test]
fn a_member_type_is_named_through_its_owner() {
    for f in [
        "f() int {\n    m := MyMap(first: MyMap.Entry(key: 40, value: 2))\n    m.get().sum()\n}",
        "f() int {\n    e := MyMap.Entry(key: 40, value: 2)\n    read(&e)\n}\nread(e &MyMap.Entry) int => e.key + e.value",
        "f() int {\n    e := MyMap.Entry(key: 40, value: 2)\n    e.twice()\n}\nMyMap.Entry::twice(&this) int => this.sum()",
        "f() int {\n    e := MyMap.Entry(key: 42, value: 0)\n    n := e.one()\n    n\n}\nMyMap.Entry::impl One { one(&this) int => this.key }\ntrait One { one(&this) int }",
    ] {
        returns(&format!("{MY_MAP}{f}"), Value::Int(42));
    }
}

#[test]
fn an_alias_is_a_member_too() {
    returns(
        "struct Shape()::{
    struct Size(w int, h int)
    type Sizes := This.Size
    area(s &This.Sizes) int => s.w * s.h
}
f() int => Shape.area(&Shape.Size(w: 6, h: 7))",
        Value::Int(42),
    );
}

/// Typeck has no enums yet, so their member types are checked as far as lowering.
#[test]
fn an_enum_owns_member_types_too() {
    let source = "enum Shape (Empty)::{
    struct Size(w int, h int)
}
f(s &Shape.Size) int => s.w";
    let compiler = faulty(source);

    let lowered = !compiler
        .faults()
        .iter()
        .any(|fault| matches!(fault, CompileFault::Lower(_)));
    assert!(lowered);
}

#[test]
fn a_member_type_has_the_type_parameters_of_its_owner() {
    returns(
        "struct Pair<K, V>(k K, v V)::{
    struct Entry(key K, value V)::{ keyOf(&this) &K => &this.key }
    entry(this) This.Entry => This.Entry(key: this.k, value: this.v)
}
f() int {
    e := Pair(k: 40, v: true).entry()
    other := Pair.Entry(key: 2, value: 1)
    read(&e) + *other.keyOf()
}
read(e &Pair<int, bool>.Entry) int => *e.keyOf()",
        Value::Int(42),
    );
}

#[test]
fn a_member_type_is_not_named_on_its_own() {
    let compiler = faulty(&format!("{MY_MAP}f(e &Entry) {{}}"));

    let faults: Vec<_> = compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Lower(fault) => Some(fault.kind().tag()),
            _ => None,
        })
        .collect();
    assert_eq!(faults, [LowerFaultTag::UnknownName]);
}

#[test]
fn a_member_type_shares_no_name_with_another_member() {
    for source in [
        "enum Shape (Circle)::{ struct Circle(r int) }",
        "struct S(n int)::{\n    struct A(n int)\n    A() {}\n}",
        "struct S(n int)::{\n    struct A(n int)\n    impl T { type A := int }\n}\ntrait T { type A }",
    ] {
        let compiler = faulty(source);

        let found = compiler.faults().iter().any(|fault| {
            matches!(fault, CompileFault::Collect(fault) if fault.kind().tag() == CollectFaultTag::DuplicateItem)
        });
        assert!(found, "{source}");
    }
}

#[test]
fn methods_of_a_generic_member_type_may_stand_elsewhere() {
    returns(
        "struct Pair<K, V>(k K, v V)::{ struct Entry(key K, value V) }
Pair<A, B>.Entry::keyOf(&this) &A => &this.key
Pair<A, B>.Entry::impl One { one(&this) int => 40 }
trait One { one(&this) int }
f() int {
    e := Pair.Entry(key: 2, value: true)
    e.one() + *e.keyOf()
}",
        Value::Int(42),
    );
}

#[test]
fn a_type_of_a_body_has_member_types() {
    returns(
        "f() int {
    struct S(e This.E)::{ struct E(x int) }
    s := S(e: S.E(x: 40))
    two(e &S.E) int => e.x + 2
    two(&s.e)
}",
        Value::Int(42),
    );
}

const UTIL: (&str, &str) = (
    "<crate>/src/util/util.sol",
    "pub struct Owner(pub n int)::{ pub struct Open(pub x int)\n struct Hidden(pub x int) }\n",
);

#[test]
fn a_member_type_is_imported_with_its_owner() {
    let main = "import crate.util.{Owner}\nf() int => read(&Owner.Open(x: 42))\nread(o &Owner.Open) int => o.x";
    let (compiler, krate) = compiled_for(Target::default(), &[("<crate>/src/lib.sol", main), UTIL]);

    let messages: Vec<_> = compiler.faults().iter().map(|it| it.message()).collect();
    assert!(messages.is_empty(), "{messages:?}");
    assert_eq!(
        run_f(&compiler, krate, Target::default()),
        Ok(Value::Int(42))
    );
}

#[test]
fn a_private_member_type_is_not_seen_from_another_package() {
    for main in [
        "import crate.util.{Owner}\nf(o &Owner.Hidden) {}",
        "import crate.util.{Owner}\nf() { x := Owner.Hidden(x: 1) }",
    ] {
        let (compiler, _) = compiled_for(Target::default(), &[("<crate>/src/lib.sol", main), UTIL]);

        let found = compiler.faults().iter().any(|fault| {
            matches!(fault, CompileFault::Lower(fault) if fault.kind().tag() == LowerFaultTag::Resolve)
        });
        assert!(found, "{main}");
    }
}
