//! `.copy` of a value that owns something (GRAMMAR 5.6): a value of its own, part by part.

use super::const_statements::gives;
use super::printing::prints;

#[test]
fn a_copied_struct_owns_its_parts() {
    prints(
        "struct Named(name str, marks [dyn]int)\npub main() {\n    mut a := Named(name: \"a\".copy, marks: [dyn]int.[1])\n    b := a.copy\n    a.name = \"changed\".copy\n    a.marks.push(2)\n    println(b.name)\n    println(b.marks.len())\n    println(a.marks.len())\n}",
        "a\n1\n2\n",
    );
}

#[test]
fn a_copied_array_tuple_and_enum_own_their_parts() {
    prints(
        "enum Held (Word(str), Nothing)\npub main() {\n    mut list := [dyn]str.[\"one\".copy]\n    other := list.copy\n    list.push(\"two\".copy)\n    println(other.len())\n    println(&other[0])\n    pair := (\"left\".copy, 3)\n    again := pair.copy\n    println(again.0)\n    held := Held.Word(\"kept\".copy)\n    second := held.copy\n    match &second {\n        .Word(word) => println(word),\n        .Nothing => println(\"nothing\"),\n    }\n}",
        "1\none\nleft\nkept\n",
    );
}

#[test]
fn a_generic_value_is_copied_as_what_it_is() {
    prints(
        "struct Wrapper<T>(value T)\ntwice<T: Clone>(value &T) (T, T) => (value.copy, value.copy)\npub main() {\n    both := twice(&Wrapper<str>(value: \"w\".copy))\n    println(both.0.value)\n    println(both.1.value)\n}",
        "w\nw\n",
    );
}

#[test]
fn what_is_not_clone_is_not_copied() {
    gives(
        "#[no(Clone)] struct Lease(name str)\nf(a &Lease) Lease => a.copy",
        &["NotYetSupported"],
    );
}
