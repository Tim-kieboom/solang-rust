//! `for .. in` over what has `IntoIterator` (GRAMMAR 5.5): `intoIter` takes the value and gives the iterator.

use super::{printing::prints, typeck_items::compiled};

const BAG: &str = "struct Down(from int)\nDown::impl Iterator {\n    type Item := int\n    next(&mut this) ?int {\n        if this.from == 0 { return None }\n        this.from -= 1\n        Some(this.from + 1)\n    }\n}\nstruct Bag(size int)\nBag::impl IntoIterator<int> {\n    intoIter(this) Down => Down(from: this.size)\n}\n";

#[test]
fn a_type_of_ones_own_is_looped_over() {
    prints(
        &format!(
            "{BAG}pub main() {{\n    mut total := 0\n    for n in Bag(size: 4) {{ total += n }}\n    println(total)\n    for at, n in Bag(size: 2) {{ println(at)\n    println(n) }}\n}}"
        ),
        "10\n0\n2\n1\n1\n",
    );
}

#[test]
fn a_set_of_std_is_looped_over_by_value_and_by_reference() {
    prints(
        "import std.collections.{Set, SortedSet}\npub main() {\n    mut set := Set<str>.()\n    set.insert(\"sol\".copy)\n    for name in &set { println(name) }\n    println(set.len())\n    for name in set { println(name) }\n    mut sorted := SortedSet<int>.()\n    sorted.insert(3)\n    sorted.insert(1)\n    for n in &sorted { println(n) }\n    for at, n in sorted {\n        println(at)\n        println(n)\n    }\n}",
        "sol\n1\nsol\n1\n3\n0\n1\n1\n3\n",
    );
}

#[test]
fn what_is_looped_over_by_value_is_used_up() {
    let faults = |source: &str| {
        let (compiler, _) = compiled(source);
        compiler
            .faults()
            .iter()
            .map(|fault| fault.name())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        faults(&format!(
            "{BAG}take(bag Bag) {{}}\nf() {{\n    bag := Bag(size: 1)\n    for n in bag {{}}\n    take(bag)\n}}"
        )),
        ["UseAfterMove"]
    );
    assert_eq!(
        faults("struct Plain(size int)\nf() {\n    for n in Plain(size: 1) {}\n}"),
        ["BoundNotMet"]
    );
}

#[test]
fn a_large_sorted_set_is_taken_apart_in_order() {
    prints(
        "import std.collections.SortedSet\npub main() {\n    mut set := SortedSet<str>.()\n    for n in 0..500 {\n        key := (n * 7919) % 500\n        set.insert(f\"{key:03}\")\n    }\n    mut last := \"\".copy\n    mut ordered := 0\n    for key in set {\n        if key > last { ordered += 1 }\n        last = key\n    }\n    println(ordered)\n    println(last)\n}",
        "500\n499\n",
    );
}

/// Each loop over a map of `name`: one name binds the pair, two bind the key and the value.
fn maps(name: &str) -> String {
    format!(
        "import std.collections.{name}\npub main() {{\n    mut map := {name}<str, int>.()\n    map.insert(\"a\".copy, 1)\n    map.insert(\"b\".copy, 2)\n    for entry in &map {{\n        (key, value) := entry\n        println(key)\n        println(value)\n    }}\n    for (key, value) in &map {{\n        println(key)\n        println(value)\n    }}\n    for key, value in &map {{\n        println(key)\n        println(value)\n    }}\n    println(map.len())\n    for key, value in map {{\n        println(key)\n        println(value)\n    }}\n    mut owned := {name}<str, str>.()\n    owned.insert(\"k\".copy, \"v\".copy)\n    for entry in owned {{\n        (key, value) := entry\n        println(key)\n        println(value)\n    }}\n}}"
    )
}

#[test]
fn a_map_is_looped_over_as_pairs_or_as_key_and_value() {
    for name in ["Map", "SortedMap"] {
        prints(
            &maps(name),
            "a\n1\nb\n2\na\n1\nb\n2\na\n1\nb\n2\n2\na\n1\nb\n2\nk\nv\n",
        );
    }
}
