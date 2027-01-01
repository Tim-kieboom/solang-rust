//! `SortedMap` and `SortedSet` of `std.collections` (docs/PRELUDE.md): B-trees, in the order of `Ord`.

use super::{printing::prints, typeck_items::compiled};

/// Puts 300 keys in, takes two thirds out again, and asks what holds of the rest after each step.
const CHURN: &str = r#"check(map &SortedMap<int, int>, count uint) {
    mut seen := 0uint
    mut before := -1
    for (key, value) in map.iter() {
        if *key <= before || *value != *key * 2 {
            println("out of order")
        }
        before = *key
        seen += 1
    }
    if seen != count || map.len() != count {
        println("a wrong count")
    }
}
pub main() {
    mut map := SortedMap<int, int>.()
    mut count := 0uint
    for i in 0..300 {
        key := i * 269 % 300
        if map.insert(key, key * 2) is Some(_) { println("there before") }
        count += 1
        if i % 20 == 0 { check(&map, count) }
    }
    check(&map, count)
    for i in 0..300 {
        key := i * 131 % 300
        if map.contains(&key) is false { println("lost") }
        if key % 3 != 0 {
            if map.remove(&key) is None { println("not removed") }
            if map.remove(&key) is Some(_) { println("removed twice") }
            count -= 1
        }
        if i % 20 == 0 { check(&map, count) }
    }
    check(&map, count)
    println(map.len())
    for i in 0..300 {
        key := i
        if map.remove(&key) is Some(value) {
            if value != key * 2 { println("a wrong value") }
        }
    }
    println(map.len())
    println(map.insert(7, 14) is None)
}
"#;

#[test]
fn the_keys_stay_in_order_through_inserts_and_removals() {
    prints(CHURN, "100\n0\ntrue\n");
}

#[test]
fn a_sorted_map_keeps_values_by_key() {
    prints(
        "pub main() {\n    mut map := SortedMap<str, int>.()\n    println(map.insert(\"pear\".copy, 3) is None)\n    map.insert(\"apple\".copy, 1)\n    map.insert(\"fig\".copy, 2)\n    println(map.insert(\"fig\".copy, 5).Some{it}.else{0})\n    println(map.get(&\"fig\".copy).Some{*it}.else{0})\n    println(map.get(&\"plum\".copy) is None)\n    if map.getMut(&\"pear\".copy) is Some(count) {\n        *count += 10\n    }\n    for key in map.keys() {\n        println(key)\n    }\n    println(map.values().fold(0, Fn{total, value => total * 100 + *value}))\n    println(map.remove(&\"apple\".copy).Some{it}.else{0})\n    println(map.len())\n    map.clear()\n    println(map.isEmpty())\n}",
        "true\n2\n5\ntrue\napple\nfig\npear\n10513\n1\n2\ntrue\n",
    );
}

#[test]
fn sorted_maps_with_the_same_entries_are_equal() {
    prints(
        "pub main() {\n    mut left := SortedMap<int, int>.()\n    mut right := SortedMap<int, int>.()\n    for i in 0..40 {\n        left.insert(i, i)\n        right.insert(39 - i, 39 - i)\n    }\n    println(left == right)\n    mut copied := left.copy\n    copied.insert(40, 40)\n    println(left == copied)\n    println(left.len())\n    mut small := SortedMap<int, int>.()\n    small.insert(2, 20)\n    small.insert(1, 10)\n    println(f\"{small:?}\")\n}",
        "true\nfalse\n40\nSortedMap(1: 10, 2: 20)\n",
    );
}

#[test]
fn a_sorted_set_gives_its_values_in_order() {
    prints(
        "pub main() {\n    mut set := SortedSet<int>.()\n    for i in 0..100 {\n        set.insert(i * 7 % 20)\n    }\n    println(set.len())\n    println(set.insert(3))\n    println(set.remove(&3))\n    println(set.contains(&3))\n    mut text := 0\n    for value in set.iter() {\n        if *value < 5 {\n            text = text * 10 + *value\n        }\n    }\n    println(text)\n    mut few := SortedSet<int>.()\n    few.insert(2)\n    few.insert(1)\n    println(f\"{few:?}\")\n    println(few == few.copy)\n    few.clear()\n    println(few.isEmpty())\n}",
        "20\nfalse\ntrue\nfalse\n124\nSortedSet(1, 2)\ntrue\ntrue\n",
    );
}

#[test]
fn a_sorted_map_is_not_changed_while_its_keys_are_read() {
    let (compiler, _) = compiled(
        "f() {\n    mut map := SortedMap<int, int>.()\n    keys := map.keys()\n    map.clear()\n    for key in keys {\n        println(*key)\n    }\n}",
    );
    let faults: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(faults, ["BorrowConflict"]);
}

#[test]
fn text_is_ordered_by_its_bytes() {
    prints(
        "pub main() {\n    println(\"apple\".copy < \"apply\".copy)\n    println(\"app\".copy < \"apple\".copy)\n    println(\"b\".copy > \"apple\".copy)\n    println(\"a\".copy <= \"a\".copy)\n    println(\"Z\".copy < \"a\".copy)\n}",
        "true\ntrue\ntrue\ntrue\ntrue\n",
    );
}
