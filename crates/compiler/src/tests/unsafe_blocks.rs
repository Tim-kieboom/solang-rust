//! `unsafe` blocks and functions (GRAMMAR 2.2, 5.12 and 5.21).

use faults::Faultable;
use typeck::TypeFaultTag;

use super::{printing::prints, typeck_items::compiled};
use crate::CompileFault;

#[track_caller]
fn assert_refused(source: &str) {
    assert_type_fault(source, TypeFaultTag::UnsafeCall);
}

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
fn an_unsafe_function_is_called_in_an_unsafe_block() {
    prints(
        "unsafe next(a int) int => a + 1\npub main() {\n    x := unsafe { next(1) }\n    println(x)\n    unsafe {\n        y := next(x)\n        println(next(y))\n    }\n    println(1 + unsafe { next(1) })\n}",
        "2\n4\n3\n",
    );
}

#[test]
fn an_unsafe_function_calls_another_without_a_block() {
    prints(
        "unsafe next(a int) int => a + 1\nunsafe twice(a int) int => next(next(a))\npub main() {\n    println(unsafe { twice(1) })\n}",
        "3\n",
    );
}

#[test]
fn an_unsafe_method_is_called_in_an_unsafe_block() {
    prints(
        "struct A(x int)\nA::{\n    unsafe get(&this) int => this.x\n    unsafe make(x int) A => A(x: x)\n}\npub main() {\n    println(unsafe { A.make(5).get() })\n}",
        "5\n",
    );
}

#[test]
fn an_unsafe_foreign_function_is_called_in_an_unsafe_block() {
    prints(
        "extern \"C\" ( unsafe abs(x i32) i32 )\npub main() {\n    println(unsafe { abs(-7) })\n}",
        "7\n",
    );
}

#[test]
fn an_unsafe_call_outside_unsafe_is_refused() {
    assert_refused("unsafe f() {}\ng() { f() }");
    assert_refused("extern \"C\" ( unsafe abs(x i32) i32 )\ng() i32 => abs(-7)");
    assert_refused(
        "struct A(x int)\nA::{ unsafe get(&this) int => this.x }\ng(a A) int => a.get()",
    );
    assert_refused("struct A(x int)\nA::{ unsafe make() A => A(x: 1) }\ng() A => A.make()");
    // the block ends where it says
    assert_refused("unsafe f() {}\ng() {\n    unsafe { f() }\n    f()\n}");
    // an impl is no more and no less `unsafe` than its trait says
    assert_type_fault(
        "trait T { f(&this) }\nstruct A(x int)\nA::impl T { unsafe f(&this) {} }",
        TypeFaultTag::TraitItemMismatch,
    );
    assert_type_fault(
        "trait T { unsafe f(&this) }\nstruct A(x int)\nA::impl T { f(&this) {} }",
        TypeFaultTag::TraitItemMismatch,
    );
    assert_refused("trait T { unsafe f(&this) }\ng<A: T>(a A) { a.f() }");
}
