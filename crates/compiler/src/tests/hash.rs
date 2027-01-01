//! `Hash` (GRAMMAR 5.14): equal values feed a `Hasher` the same, and the trait is implicit where every part
//! of a type has it.

use typeck::TypeFaultTag;

use super::printing::prints;
use super::typeck_items::compiled;
use crate::CompileFault;

const OF: &str = "import std.cmp.Hasher\n\nof<T: Hash>(value &T) u64 {\n    mut hasher := Hasher.()\n    value.hash(&mut hasher)\n    hasher.finish()\n}\n";

/// Each pair of `main` says whether the two values have one hash.
#[track_caller]
fn hashes(items: &str, pairs: &[(&str, &str, bool)]) {
    let mut main = String::new();
    let mut expected = String::new();
    for (left, right, same) in pairs {
        main.push_str(&format!("    println(of(&{left}) == of(&{right}))\n"));
        expected.push_str(&format!("{same}\n"));
    }
    prints(&format!("{OF}{items}\npub main() {{\n{main}}}"), &expected);
}

#[test]
fn numbers_chars_and_bools_are_hashed_by_their_value() {
    hashes(
        "",
        &[
            ("1", "1", true),
            ("1", "2", false),
            ("-1", "-1", true),
            ("-1", "1", false),
            ("u128.MAX", "u128.MAX", true),
            ("u128.MAX", "u128.(u64.MAX)", false),
            ("'a'", "'a'", true),
            ("'a'", "'b'", false),
            ("true", "false", false),
        ],
    );
}

#[test]
fn a_text_is_hashed_by_its_bytes() {
    hashes(
        "",
        &[
            ("f\"ab\"", "f\"ab\"", true),
            ("f\"ab\"", "f\"ba\"", false),
            ("f\"\"", "f\"a\"", false),
        ],
    );
}

#[test]
fn a_struct_an_enum_and_a_distinct_type_are_hashed_by_their_parts() {
    hashes(
        "struct Point(x int, y int)\nstruct Named(name str, at Point)\nenum Shape (Dot, Line(int), Box(w int, h int))\ntype Id := distinct u32\n",
        &[
            ("Point(x: 1, y: 2)", "Point(x: 1, y: 2)", true),
            ("Point(x: 1, y: 2)", "Point(x: 2, y: 1)", false),
            (
                "Named(name: f\"a\", at: Point(x: 0, y: 0))",
                "Named(name: f\"b\", at: Point(x: 0, y: 0))",
                false,
            ),
            ("Shape.Line(3)", "Shape.Line(3)", true),
            ("Shape.Line(3)", "Shape.Line(4)", false),
            ("Shape.Dot", "Shape.Line(0)", false),
            ("Shape.Box(w: 1, h: 2)", "Shape.Box(w: 2, h: 1)", false),
            ("Id.(1)", "Id.(1)", true),
            ("Id.(1)", "Id.(2)", false),
        ],
    );
}

#[test]
fn an_array_and_a_tuple_are_hashed_by_their_items() {
    hashes(
        "",
        &[
            ("[dyn]int.[1, 2]", "[dyn]int.[1, 2]", true),
            ("[dyn]int.[1, 2]", "[dyn]int.[2, 1]", false),
            ("(1, f\"a\")", "(1, f\"a\")", true),
            ("(1, f\"a\")", "(1, f\"b\")", false),
        ],
    );
}

#[test]
fn a_hash_that_is_written_is_the_one_used() {
    hashes(
        "struct Odd(kept int, left int)\nOdd::{\n    impl PartialEq {\n        eq(&this, other &Odd) bool => this.kept == other.kept\n    }\n\n    impl Eq {}\n\n    impl Hash {\n        hash(&this, hasher &mut Hasher) => this.kept.hash(hasher)\n    }\n}\n",
        &[("Odd(kept: 1, left: 2)", "Odd(kept: 1, left: 3)", true)],
    );
}

#[test]
fn what_holds_a_float_has_no_hash() {
    let source = format!("{OF}struct Reading(value f64)\nf(r &Reading) u64 => of(r)\n");
    let (compiler, _) = compiled(&source);
    let tags: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind.tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect();
    assert_eq!(tags, [TypeFaultTag::BoundNotMet]);
}

#[test]
fn a_key_of_a_map_has_a_hash() {
    let source = "f() {\n    mut map := Map<f64, int>.()\n    map.insert(1.0, 1);\n}\n";
    let (compiler, _) = compiled(source);
    let tags: Vec<_> = compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind.tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect();
    // both of `K: Hash + Eq`
    assert_eq!(tags, [TypeFaultTag::BoundNotMet, TypeFaultTag::BoundNotMet]);
}
