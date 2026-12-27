//! `X.type` (GRAMMAR 5.13), on a type that is known where it is written.

use super::const_statements::gives;
use super::printing::prints;

#[test]
fn the_name_of_a_type() {
    prints(
        "struct P(x int)\nenum E (A, B)\npub main() {\n    println(P.type.name())\n    println(E.type.name())\n    println(int.type.name())\n    println(P.type.isEnum())\n    println(E.type.isEnum())\n}",
        "P\nE\nint\nfalse\ntrue\n",
    );
}

#[test]
fn this_type_is_the_type_of_the_method_block() {
    prints(
        "struct P(x int)\nP::{ kind(&this) &'static str => This.type.name() }\npub main() { println(P(x: 1).kind()) }",
        "P\n",
    );
}

#[test]
fn a_const_for_goes_over_the_fields_and_the_variants() {
    prints(
        "struct P(x int, y str)\nenum E (A, B(int))\npub main() {\n    const for field in P.type.fields() {\n        println(field.name)\n    }\n    const for variant in E.type.variants() {\n        println(variant.name)\n    }\n}",
        "x\ny\nA\nB\n",
    );
}

#[test]
fn what_reflection_gives_is_a_compile_time_value() {
    prints(
        "struct P(x int, y str)\npub main() {\n    const INFO := P.type\n    const if INFO.isEnum() { println(\"enum\") } else { println(INFO.name()) }\n    const for field in INFO.fields() {\n        const if INFO.isEnum() { println(\"never\") } else { println(field.name) }\n    }\n}",
        "P\nx\ny\n",
    );
}

#[test]
fn a_type_info_is_not_stored_at_run_time() {
    for source in [
        "struct P(x int)\nf() { x := P.type }",
        "struct P(x int)\nf() { P.type }",
        "struct P(x int)\nf() { x := P.type.fields() }",
        "struct P(x int)\nf() { const for field in P.type.fields() { x := field } }",
        "struct P(x int)\ng<T>(t T) {}\nf() { g(P.type) }",
    ] {
        gives(source, &["RuntimeTypeInfo"]);
    }
}

#[test]
fn what_reflection_does_not_give_is_said() {
    gives("struct P(x int)\nf() { P.type.nope() }", &["UnknownItem"]);
    gives(
        "struct P(x int)\nf() { const for field in P.type.fields() { field.nope } }",
        &["UnknownItem"],
    );
    gives("f() { Nope.type.name() }", &["UnknownName"]);
}

#[test]
fn a_field_gives_its_type() {
    prints(
        "struct P(x int, y bool)\nname<T>() &'static str => T.type.name()\npub main() {\n    const for field in P.type.fields() {\n        println(field.ty.name())\n        println(name<field.ty>())\n    }\n}",
        "int\nint\nbool\nbool\n",
    );
}

#[test]
fn get_reads_the_field_that_is_reflected() {
    prints(
        "struct P(x int, y bool)\nshow<T>(value &T) {\n    const for field in T.type.fields() {\n        println(field.name)\n        println(get(value, field))\n    }\n}\npub main() {\n    p := P(x: 7, y: true)\n    show(&p)\n}",
        "x\n7\ny\ntrue\n",
    );
}

#[test]
fn get_takes_a_field_of_what_it_reads() {
    gives(
        "struct P(x int)\nstruct Q(y int)\nf(q &Q) { const for field in P.type.fields() { x := get(q, field) } }",
        &["MismatchedTypes"],
    );
    gives(
        "struct P(x int)\nf(p &P) { get(p, 1) }",
        &["MismatchedTypes"],
    );
    gives(
        "struct S(a u8)\nstruct P(s S)\nf(p &P) { const for field in P.type.fields() { s := get(p, field) } }",
        &["MoveOutOfBorrow"],
    );
}

#[test]
fn a_variant_without_a_payload_is_made_from_what_reflects_it() {
    prints(
        "enum Op (Add, Sub)\nshow(op Op) { match op {\n    .Add => println(\"add\"),\n    .Sub => println(\"sub\"),\n} }\nmake<T>() {\n    const for v in T.type.variants() {\n        show(Op.(v))\n    }\n}\npub main() {\n    make<Op>()\n}",
        "add\nsub\n",
    );
    gives(
        "enum E (A(int))\nf() { const for v in E.type.variants() { x := E.(v) } }",
        &["MissingArgument"],
    );
}

#[test]
fn a_const_match_goes_by_the_kind_of_a_type() {
    prints(
        "struct P(x int, y int)\nenum E (A, B)\ndescribe<T>() {\n    const match T.type {\n        .Struct(info) => { const for field in info.fields() { println(field.name) } },\n        .Enum(info) => { const for v in info.variants() { println(v.name) } },\n        .Primitive(name) => println(name),\n        _ => println(\"other\"),\n    }\n}\npub main() {\n    describe<P>()\n    describe<E>()\n    describe<u8>()\n}",
        "x\ny\nA\nB\nu8\n",
    );
    gives(
        "f() { const match int.type { .Struct(info) => {} } }",
        &["NonExhaustiveMatch"],
    );
    gives(
        "f() { const match int.type { .Nope => {}, _ => {} } }",
        &["UnknownItem"],
    );
}

#[test]
fn a_function_called_get_is_the_one_that_is_called() {
    prints(
        "get(a int, b int) int => a + b\npub main() { println(get(1, 2)) }",
        "3\n",
    );
    prints(
        "pub main() {\n    get(a int, b int) int => a * b\n    println(get(2, 3))\n}",
        "6\n",
    );
}

#[test]
fn only_a_value_that_is_a_type_stands_for_one() {
    gives(
        "g<T>() {}\nf() {\n    x := 1\n    g<x.ty>()\n}",
        &["NotATypeValue"],
    );
}
