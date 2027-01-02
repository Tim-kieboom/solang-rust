//! Owned text and the fixed-length array it is made of (GRAMMAR 3.3): `prints` also sees that nothing leaks.

use super::fault_explain::names_of;
use super::interpreter::returns;
use super::printing::{left_over, prints};
use interpreter::Value;

#[test]
fn a_growable_array_becomes_a_fixed_one() {
    prints(
        "pub main() {\n    mut list := [dyn]u8.()\n    list.push(1)\n    list.push(2)\n    owned := []u8.(list)\n    empty := []u8.([dyn]u8.())\n    println(1)\n}",
        "1\n",
    );
}

#[test]
fn a_fixed_array_drops_its_elements() {
    prints(
        "struct Loud(n int)\nLoud::impl Drop {\n    drop(&mut this) { println(this.n) }\n}\npub main() {\n    mut list := [dyn]Loud.()\n    list.push(Loud(n: 1))\n    list.push(Loud(n: 2))\n    owned := []Loud.(list)\n    println(0)\n}",
        "0\n1\n2\n",
    );
}

#[test]
fn text_is_built_and_borrowed() {
    prints(
        "show(text &str) { println(text) }\npub main() {\n    mut builder := StringBuilder.()\n    builder.pushStr(\"a long enough text to grow \")\n    builder.pushStr(\"twice\")\n    owned := str.(builder)\n    show(&owned)\n    println(owned.len())\n}",
        "a long enough text to grow twice\n32\n",
    );
}

#[test]
fn a_character_is_pushed_as_utf8() {
    prints(
        "pub main() {\n    mut builder := StringBuilder.()\n    builder.push('a')\n    builder.push('é')\n    builder.push('€')\n    builder.push('😀')\n    println(builder.len())\n    owned := str.(builder)\n    println(&owned)\n}",
        "10\naé€😀\n",
    );
}

#[test]
fn a_value_with_a_display_becomes_text() {
    prints(
        "struct P(x int)\nP::impl Display {\n    fmt(&this, f &mut Formatter&) Res<none, FmtError> {\n        f.write(\"P \")?\n        f.write(\"one\")\n    }\n}\npub main() {\n    text := P(x: 1).displayStr()\n    println(&text)\n}",
        "P one\n",
    );
}

#[test]
fn a_character_is_a_u32_and_an_integer_is_cut_lossily() {
    prints(
        "pub main() {\n    println(u32.('a'))\n    println(u8.lossy(300u32))\n    println(u8.lossy(-1))\n}",
        "97\n44\n255\n",
    );
}

#[test]
fn the_base_behind_a_mutable_reference_takes_unsafe() {
    let source = "type B := distinct [dyn]u8\nf(b &mut B) { <&mut [dyn]u8>.(b).push(1) }";
    assert_eq!(names_of(source), ["NotYetSupported"]);
}

#[test]
fn text_owned_and_borrowed_compare_both_ways() {
    // GRAMMAR 3 and PRELUDE 4 (O180)
    returns(
        "f() int {\n    a := \"sol\".copy\n    b := \"sol\"\n    if a == b && b == a && a == \"sol\" && b != \"gol\" { 1 } else { 0 }\n}",
        Value::Int(1),
    );
}

#[test]
fn a_byte_string_is_a_slice_of_its_bytes() {
    super::printing::prints(
        "first(bytes [&]u8) u8 => bytes[0]\nmarker() [&'static]u8 => b\"a\\xffz\"\npub main() {\n    println(b\"\".len())\n    println(first(b\"a\"))\n    for byte in marker() { println(*byte) }\n}",
        "0\n97\n97\n255\n122\n",
    );
}

/// `&mut str` is a reference to the owned `str`, which can be given a new one (GRAMMAR 3.3, O188).
#[test]
fn a_mutable_reference_to_text_replaces_it() {
    prints(
        "reset(name &mut str) { *name = \"x\".copy }\nput<T>(slot &mut T, value T) { *slot = value }\npub main() {\n    mut text := \"a\".copy\n    reset(&mut text)\n    println(&text)\n    put(&mut text, \"b\".copy)\n    println(&text)\n    old := replace(&mut text, \"c\".copy)\n    println(f\"{old} {text}\")\n}",
        "x\nb\nb c\n",
    );
}

#[test]
fn an_owned_text_in_another_value_is_replaced() {
    prints(
        "enum Named(Name(str), Nameless)\nstruct Held(name str)\nrename(named &mut Named) {\n    match named {\n        .Name(name) => {\n            *name = \"renamed\".copy\n        },\n        .Nameless => {},\n    }\n}\nset(held &mut Held) { held.name = \"set\".copy }\npub main() {\n    mut list := [dyn]str.()\n    list.push(\"a\".copy)\n    list.push(\"b\".copy)\n    list[0] = \"first\".copy\n    for item in &mut list {\n        println(&*item)\n        *item = \"each\".copy\n    }\n    println(f\"{list[0]} {list[1]}\")\n    mut named := Named.Name(\"old\".copy)\n    rename(&mut named)\n    match &named {\n        .Name(name) => println(name),\n        .Nameless => {},\n    }\n    mut held := Held(name: \"x\".copy)\n    set(&mut held)\n    println(&held.name)\n}",
        "first\nb\neach each\nrenamed\nset\n",
    );
}

/// What reads the text through a `&mut str` reads it as a `&str` does.
#[test]
fn a_mutable_reference_to_text_is_read_as_text() {
    prints(
        "size(text &str) uint => text.len()\nlook(text &mut str) {\n    println(size(text))\n    println(text.len())\n    println(&*text)\n    println(text == \"abc\")\n    view &str := text\n    println(view)\n}\npub main() {\n    mut text := \"abc\".copy\n    look(&mut text)\n}",
        "3\n3\nabc\ntrue\nabc\n",
    );
}

#[test]
fn the_text_that_was_replaced_is_dropped() {
    let left = left_over(
        "pub main() {\n    mut list := [dyn]str.()\n    list.push(\"a\".copy)\n    list[0] = \"b\".copy\n    mut text := \"c\".copy\n    old := replace(&mut text, \"d\".copy)\n    *(&mut text) = \"e\".copy\n}",
    );
    assert_eq!((left.allocations, left.bytes), (0, 0));
}
