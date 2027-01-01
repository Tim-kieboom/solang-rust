//! The methods of `std` that a program reaches for first (docs/PRELUDE.md 4).

use super::{printing::prints, typeck_items::compiled};

fn prints_main(main: &str, expected: &str) {
    prints(&format!("pub main() {{\n    {main}\n}}"), expected);
}

#[test]
fn a_char_says_what_it_is() {
    prints_main(
        "println('7'.isDigit())\n    println('a'.isDigit())\n    println('Z'.isAlpha())\n    println('_'.isAlpha())\n    println('a'.lenUtf8())\n    println('é'.lenUtf8())\n    println('€'.lenUtf8())\n    println('\\u{1F600}'.lenUtf8())",
        "true\nfalse\ntrue\nfalse\n1\n2\n3\n4\n",
    );
}

#[test]
fn an_option_is_made_a_result_and_taken() {
    prints_main(
        "mut held ?int := Some(3)\n    taken := held.take()\n    println(taken.Some{ it }.else{ 0 })\n    println(held is None)\n    ok := taken.okOr(\"none\")\n    println(ok is Ok(3))\n    missing := held.okOr(\"none\")\n    match missing {\n        Ok(_) => println(\"some\"),\n        Err(e) => println(e),\n    }",
        "3\ntrue\ntrue\nnone\n",
    );
}

#[test]
fn a_text_gives_its_chars() {
    prints_main(
        "for c in \"a€é\".chars() { println(c) }\n    text := \"hi\"\n    println(text[1..].chars().next().Some{ it }.else{ '?' })",
        "a\n€\né\ni\n",
    );
}

#[test]
fn a_text_is_searched() {
    prints_main(
        "text := \"é.b.c\"\n    println(text.find('.').Some{ it }.else{ 99 })\n    println(text.rfind('.').Some{ it }.else{ 99 })\n    println(text.find('x') is None)\n    println(text.startsWith(\"é.\"))\n    println(text.endsWith(\".c\"))\n    println(text.endsWith(\"é\"))\n    println(\"c\".endsWith(text))",
        "2\n4\ntrue\ntrue\ntrue\nfalse\nfalse\n",
    );
}

#[test]
fn a_text_is_repeated() {
    prints_main(
        "println(\"ab\".repeat(3))\n    println(\"ab\".repeat(0).len())",
        "ababab\n0\n",
    );
}

#[test]
fn a_dyn_array_is_read_with_a_check_and_iterated() {
    prints_main(
        "xs := [dyn]int.[4, 5]\n    println(xs.get(1).Some{ *it }.else{ 0 })\n    println(xs.get(2) is None)\n    for x in xs.iter() { println(x) }",
        "5\ntrue\n4\n5\n",
    );
}

#[test]
fn a_float_has_a_square_root() {
    prints_main(
        "println(16.0.sqrt() == 4.0)\n    println(2.25.sqrt() == 1.5)",
        "true\ntrue\n",
    );
}

#[test]
fn a_number_is_read_from_text() {
    prints_main(
        "println(u8.parse(\"255\").Ok{ int.(it) }.else{ -1 })\n    println(i8.parse(\"-128\").Ok{ int.(it) }.else{ -1 })\n    println(int.parse(\"+42\").Ok{ it }.else{ -1 })\n    println(f64.parse(\"2.5\").Ok{ it == 2.5 }.else{ false })\n    println(f64.parse(\"-1e3\").Ok{ it == -1000.0 }.else{ false })\n    println(f64.parse(\"0.1\").Ok{ it == 0.1 }.else{ false })",
        "255\n-128\n42\ntrue\ntrue\ntrue\n",
    );
}

#[test]
fn a_text_that_is_no_number_says_why() {
    prints_main(
        "show(u8.parse(\"\"))\n    show(u8.parse(\"256\"))\n    show(u8.parse(\"-1\"))\n    show(u8.parse(\"1x\"))\n    match f64.parse(\"1.\") {\n        Ok(_) => println(\"number\"),\n        Err(e) => println(e),\n    }\n}\nshow(read Res<u8, ParseError>) {\n    match read {\n        Ok(n) => println(n),\n        Err(e) => println(e),\n    }",
        "cannot parse a value from an empty string\nnumber too large for the type\ninvalid digit '-' at position 0\ninvalid digit 'x' at position 1\nexpected a number\n",
    );
}

#[test]
fn a_map_keeps_a_value_for_each_key() {
    prints_main(
        "mut vars := Map<str, int>.()\n    println(vars.get(\"a\") is None)\n    println(vars.insert(f\"a\", 1) is None)\n    println(vars.insert(f\"b\", 2) is None)\n    println(vars.insert(f\"a\", 3).Some{ it }.else{ 0 })\n    println(vars.get(\"a\").Some{ *it }.else{ 0 })\n    println(vars.get(\"b\").Some{ *it }.else{ 0 })\n    println(vars.contains(\"c\"))\n    println(vars.len())",
        "true\ntrue\ntrue\n1\n3\n2\nfalse\n2\n",
    );
}

#[test]
fn a_value_is_taken_out_of_a_map() {
    prints_main(
        "mut vars := Map<str, str>.()\n    vars.insert(f\"a\", f\"one\")\n    vars.insert(f\"b\", f\"two\")\n    vars.insert(f\"c\", f\"three\")\n    println(vars.remove(&f\"x\") is None)\n    println(vars.remove(&f\"a\").Some{ it }.else{ f\"\" })\n    println(vars.remove(&f\"a\") is None)\n    println(vars.len())\n    println(vars.get(&f\"b\").Some{ it.len() }.else{ 0 })\n    println(vars.get(&f\"c\").Some{ it.len() }.else{ 0 })\n    println(vars.remove(&f\"c\") is Some(_))\n    println(vars.remove(&f\"b\") is Some(_))\n    println(vars.isEmpty())",
        "true\none\ntrue\n2\n3\n5\ntrue\ntrue\ntrue\n",
    );
}

#[test]
fn a_value_of_a_map_is_changed_in_place() {
    prints_main(
        "mut counts := Map<str, int>.()\n    counts.insert(f\"a\", 1)\n    if counts.getMut(&f\"a\") is Some(count) {\n        *count += 41\n    }\n    println(counts.get(&f\"a\").Some{ *it }.else{ 0 })\n    println(counts.getMut(&f\"b\") is None)",
        "42\ntrue\n",
    );
}

#[test]
fn a_map_is_looped_over_by_key_and_value() {
    prints_main(
        "mut ages := Map<str, int>.()\n    for key, value in &ages { println(\"none\") }\n    ages.insert(f\"ab\", 1)\n    ages.insert(f\"c\", 20)\n    mut letters := 0uint\n    mut total := 0\n    for name, age in &ages {\n        letters += name.len()\n        total += *age\n    }\n    println(letters)\n    println(total)\n    println(ages.len())",
        "3\n21\n2\n",
    );
}

#[test]
fn a_map_with_many_keys_finds_those_that_are_left() {
    prints_main(
        "mut squares := Map<int, int>.()\n    for n in 0..200 { squares.insert(n, n * n); }\n    println(squares.len())\n    for n in 0..200 {\n        if n % 3 == 0 { squares.remove(&n); }\n    }\n    println(squares.len())\n    mut wrong := 0\n    for n in 0..200 {\n        match squares.get(&n) {\n            Some(square) => { if n % 3 == 0 || *square != n * n { wrong += 1 } },\n            None => { if n % 3 != 0 { wrong += 1 } },\n        }\n    }\n    println(wrong)\n    for n in 0..200 { squares.insert(n, n); }\n    println(squares.len())\n    println(squares.get(&199).Some{ *it }.else{ 0 })",
        "200\n133\n0\n200\n199\n",
    );
}

#[test]
fn maps_with_the_same_entries_are_equal_in_any_order() {
    prints_main(
        "mut one := Map<str, int>.()\n    mut other := Map<str, int>.()\n    one.insert(f\"a\", 1)\n    one.insert(f\"b\", 2)\n    other.insert(f\"b\", 2)\n    println(one == other)\n    other.insert(f\"a\", 1)\n    println(one == other)\n    other.insert(f\"a\", 3)\n    println(one != other)\n    println(one.copy == one)",
        "false\ntrue\ntrue\ntrue\n",
    );
}

#[test]
fn a_dyn_array_takes_a_value_in_the_middle() {
    prints_main(
        "mut xs := [dyn]str.()\n    xs.insert(0, \"c\".copy)\n    xs.insert(0, \"a\".copy)\n    xs.insert(1, \"b\".copy)\n    xs.insert(3, \"d\".copy)\n    xs.insert(4, \"e\".copy)\n    println(xs.join(\"\"))",
        "abcde\n",
    );
}

#[test]
fn a_dyn_array_is_drained_of_everything() {
    prints_main(
        "mut xs := [dyn]str.[\"a\".copy, \"b\".copy, \"c\".copy]\n    for x in xs.drain(..) { print(x) }\n    println(xs.len())\n    xs.push(\"d\".copy)\n    println(xs.join(\"\"))\n    for x in xs.drain(..) { break }\n    println(xs.len())",
        "abc0\nd\n0\n",
    );
}

#[test]
fn a_builder_is_built_into_a_text() {
    prints_main(
        "mut out := StringBuilder.()\n    out.pushStr(\"so\")\n    out.pushStr(\"l\")\n    println(out.build())",
        "sol\n",
    );
}

#[test]
fn a_slice_is_copied_into_a_dyn_array() {
    prints_main(
        "mut first := [dyn]str.[\"a\".copy, \"b\".copy]\n    slice [&]str := &first\n    copied := [dyn]str.(slice)\n    first.push(\"c\".copy)\n    println(copied.join(\"\"))\n    println(first.join(\"\"))\n    println([dyn]int.().len())",
        "ab\nabc\n0\n",
    );
}

#[test]
fn a_map_gives_its_entries_keys_and_values() {
    prints(
        "import std.collections.Map\npub main() {\n    mut map := Map<str, int>.()\n    map.insert(\"a\".copy, 1)\n    map.insert(\"b\".copy, 2)\n    mut sum := 0\n    for (key, value) in map.iter() {\n        sum += int.lossy(key.len()) * *value\n    }\n    println(sum)\n    mut letters := 0uint\n    for key in map.keys() {\n        letters += key.len()\n    }\n    println(letters)\n    println(map.values().fold(0, Fn{total, value => total + *value}))\n    println(map.keys().count())\n}",
        "3\n2\n3\n2\n",
    );
}

#[test]
fn a_cleared_map_is_used_again() {
    prints(
        "import std.collections.Map\npub main() {\n    mut map := Map<int, str>.()\n    for i in 0..20 {\n        map.insert(i, \"x\".copy)\n    }\n    map.clear()\n    println(map.len())\n    println(map.contains(&3))\n    map.insert(3, \"y\".copy)\n    println(map.len())\n    println(map.contains(&3))\n}",
        "0\nfalse\n1\ntrue\n",
    );
}

#[test]
fn a_map_is_not_changed_while_its_keys_are_read() {
    let (compiler, _) = compiled(
        "import std.collections.Map\nf() {\n    mut map := Map<int, int>.()\n    keys := map.keys()\n    map.clear()\n    for key in keys {\n        println(*key)\n    }\n}",
    );
    let faults: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(faults, ["BorrowConflict"]);
}

#[test]
fn a_set_holds_each_value_once() {
    prints(
        "import std.collections.Set\npub main() {\n    mut seen := Set<str>.()\n    println(seen.isEmpty())\n    println(seen.insert(\"a\".copy))\n    println(seen.insert(\"b\".copy))\n    println(seen.insert(\"a\".copy))\n    println(seen.len())\n    println(seen.contains(&\"a\".copy))\n    println(seen.remove(&\"a\".copy))\n    println(seen.remove(&\"a\".copy))\n    println(seen.contains(&\"a\".copy))\n    println(seen.len())\n}",
        "true\ntrue\ntrue\nfalse\n2\ntrue\ntrue\nfalse\nfalse\n1\n",
    );
}

#[test]
fn a_set_is_looped_over_and_cleared() {
    prints(
        "import std.collections.Set\npub main() {\n    mut numbers := Set<int>.()\n    for i in 0..40 {\n        numbers.insert(i % 10)\n    }\n    mut sum := 0\n    for number in numbers.iter() {\n        sum += *number\n    }\n    println(sum)\n    numbers.clear()\n    println(numbers.len())\n    println(numbers.insert(3))\n}",
        "45\n0\ntrue\n",
    );
}

#[test]
fn sets_with_the_same_values_are_equal() {
    prints(
        "import std.collections.Set\npub main() {\n    mut left := Set<int>.()\n    mut right := Set<int>.()\n    left.insert(1)\n    left.insert(2)\n    right.insert(2)\n    println(left == right)\n    right.insert(1)\n    println(left == right)\n    mut copied := left.copy\n    copied.insert(3)\n    println(left == copied)\n    println(left.len())\n    mut one := Set<int>.()\n    one.insert(7)\n    println(f\"{one:?}\")\n}",
        "false\ntrue\nfalse\n2\nSet(7)\n",
    );
}

#[test]
fn the_bytes_of_a_text_are_read() {
    prints_main(
        "s := \"hé\"\n    bytes := s.bytes()\n    println(bytes.len())\n    println(bytes[0])\n    owned := \"ab\".copy\n    println(owned.bytes()[1])",
        "3\n104\n98\n",
    );
}

const BOXED: &str = "mut list := [dyn]int.()\n    list.push(4)\n    list.push(5)\n    list.push(6)\n    mut owned := []int.(list)\n    ";

#[test]
fn a_boxed_array_says_how_long_it_is() {
    prints_main(
        &format!("{BOXED}println(owned.len())\n    println([]int.([dyn]int.()).isEmpty())"),
        "3\ntrue\n",
    );
    prints(
        "f<L: Len>(x &L) uint => x.len()\npub main() {\n    owned := []int.([dyn]int.[1, 2])\n    println(f(&owned))\n}",
        "2\n",
    );
}

#[test]
fn a_boxed_array_is_indexed_and_changed() {
    prints_main(
        &format!(
            "{BOXED}println(owned[0])\n    owned[1] = 9\n    println(owned[1])\n    println(owned[1..].len())\n    view := &owned\n    println(view[2])"
        ),
        "4\n9\n2\n6\n",
    );
}

#[test]
fn a_boxed_array_has_the_methods_of_a_slice() {
    prints_main(
        &format!(
            "{BOXED}println(owned.get(1uint) is Some(..))\n    println(owned.first() is Some(..))\n    mut sum := 0\n    for x in &owned {{\n        sum += *x\n    }}\n    println(sum)\n    view := &owned[..]\n    println(view.len())"
        ),
        "true\ntrue\n15\n3\n",
    );
}

#[test]
fn a_boxed_array_is_shown_for_debugging() {
    prints_main(
        &format!(
            "{BOXED}println(f\"{{owned:?}}\")\n    empty := []str.([dyn]str.())\n    println(f\"{{empty:?}}\")"
        ),
        "[4, 5, 6]\n[]\n",
    );
}

#[test]
fn a_slice_says_whether_it_starts_with_another() {
    prints_main(
        "list := [dyn]int.[1, 2, 3]\n    whole := &list[..]\n    println(whole.startsWith(&list[0..2]))\n    println(whole.startsWith(whole))\n    println(whole.startsWith(&list[0..0]))\n    println(whole.startsWith(&list[1..]))\n    println(list[0..1].startsWith(whole))",
        "true\ntrue\ntrue\nfalse\nfalse\n",
    );
}

#[test]
fn slices_are_compared_item_by_item() {
    prints_main(
        "list := [dyn]int.[1, 2, 3]\n    whole := &list[..]\n    println(whole == &list[..])\n    println(whole == &list[0..2])\n    println(&list[1..2] == &list[0..1])\n    println(whole != &list[0..2])\n    println(list[1..] != list[1..])\n    println(list[0..0] == list[3..])",
        "true\nfalse\nfalse\ntrue\nfalse\ntrue\n",
    );
}

#[test]
fn slices_of_text_are_compared() {
    prints_main(
        "names := [dyn]str.[f\"a\", f\"b\"]\n    same := [dyn]str.[f\"a\", f\"b\"]\n    println(&names[..] == &same[..])\n    println(&names[1..] == &same[..1])",
        "true\nfalse\n",
    );
}

#[test]
fn bytes_are_read_as_text() {
    prints_main(
        "line := \"let é = 1\"\n    bytes := line.bytes()\n    word := str.fromUtf8(&bytes[0..3])\n    println(word.Some{ it }.else{ \"?\" })\n    println(str.fromUtf8(&bytes[4..6]).Some{ it }.else{ \"?\" })\n    println(str.fromUtf8(&bytes[4..5]) is None)\n    empty := str.fromUtf8(&bytes[0..0])\n    println(empty.Some{ it.len() }.else{ 9 })",
        "let\né\ntrue\n0\n",
    );
}
