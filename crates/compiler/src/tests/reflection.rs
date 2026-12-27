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
fn a_type_parameter_is_not_reflected_yet() {
    gives(
        "f<T>() { T.type.name() }\ng() { f<int>() }",
        &["NotYetSupported"],
    );
}
