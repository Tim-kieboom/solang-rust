//! `T.(x)`: the casts a type declares (GRAMMAR 2.4) and those of a `distinct` type (2.10).

use super::fault_explain::names_of;
use super::printing::prints;

#[test]
fn a_declared_cast_is_called_with_the_value_and_without_one() {
    prints(
        "struct Data(value int)\nData::This.(value int) => This(value: value * 2)\nData::This.() => This(value: 7)\npub main() {\n    println(Data.(4).value)\n    println(Data.().value)\n}",
        "8\n7\n",
    );
    prints(
        "struct Data(value int)\nData::{\n    This.(flag bool) => This(value: if flag { 1 } else { 0 })\n    This.(value int) => This(value: value)\n}\npub main() {\n    println(Data.(true).value)\n    println(Data.(5).value)\n}",
        "1\n5\n",
    );
}

#[test]
fn a_cast_of_a_generic_type_takes_its_argument_from_the_value() {
    prints(
        "struct Wrapper<T>(value T)\nWrapper<T>::This.(value T) => This(value: value)\npub main() { println(Wrapper.(3).value) }",
        "3\n",
    );
}

#[test]
fn a_distinct_type_is_made_from_its_base_and_gives_it_back() {
    prints(
        "type Meters := distinct f64\ntype Count := distinct int\ndouble(c Count) int => int.(c) * 2\npub main() {\n    println(double(Count.(21)))\n    m := Meters.(2.5)\n    x := f64.(m)\n    println(x > 2.0)\n}",
        "42\ntrue\n",
    );
    prints(
        "type Bytes := distinct [dyn]u8\nBytes::This.() => This.([dyn]u8.())\npub main() {\n    mut list := [dyn]u8.(Bytes.())\n    list.push(3u8)\n    bytes := Bytes.(list)\n}",
        "",
    );
}

#[test]
fn a_distinct_type_may_have_casts_from_other_types() {
    prints(
        "type Count := distinct int\nCount::This.(flag bool) => This.(if flag { 1 } else { 0 })\npub main() {\n    println(int.(Count.(true)))\n    println(int.(Count.(9)))\n}",
        "1\n9\n",
    );
}

#[test]
fn the_cast_from_the_base_cannot_be_written() {
    assert_eq!(
        names_of("type Meters := distinct f64\nMeters::This.(value f64) => This.(value)"),
        ["DuplicateItem"]
    );
}

#[test]
fn only_a_distinct_type_without_a_limit_says_who_may_cast_into_it() {
    assert_eq!(names_of("type Id := pub uint"), ["VisibilityNotAllowed"]);
    assert_eq!(
        names_of("type P := distinct pub u8 limit 1..=5"),
        ["VisibilityNotAllowed"]
    );
}

#[test]
fn a_cast_into_a_distinct_type_is_as_visible_as_written() {
    let types =
        "// file: a/a.sol\npub type Meters := distinct pub f64\npub type Email := distinct int\n";
    let used = |body: &str| format!("import crate.a.{{Email, Meters}}\n{body}\n{types}");
    assert_eq!(names_of(&used("pub f() { m := Meters.(1.0) }")), [""; 0]);
    assert_eq!(
        names_of(&used("pub f() { e := Email.(1) }")),
        ["PrivateItem"]
    );
}

#[test]
fn a_string_builder_is_made_empty() {
    prints(
        "pub main() {\n    b := StringBuilder.()\n    println(b.len())\n}",
        "0\n",
    );
}

#[test]
fn a_reference_to_a_distinct_type_gives_one_to_its_base() {
    prints(
        "type Id := distinct int\nread(id &Id) int => *<&int>.(id)\npub main() {\n    id := Id.(5)\n    println(read(&id))\n}",
        "5\n",
    );
}

#[test]
fn a_type_may_hide_its_base() {
    assert_eq!(
        names_of("#[noBaseCast] type Handle := distinct int\nf(h Handle) int => int.(h)"),
        ["NotYetSupported"]
    );
}

#[test]
fn a_char_goes_out_to_an_integer_that_holds_every_char() {
    prints(
        "pub main() {\n    c := '\\u{1F600}'\n    println(u32.(c))\n    println(i32.(c))\n    println(int.(c))\n    println(uint.(c))\n    println(i64.(c))\n    println(u128.('a'))\n}",
        "128512\n128512\n128512\n128512\n128512\n97\n",
    );
}

#[test]
fn a_byte_is_a_char() {
    prints(
        "pub main() {\n    byte := 233u8\n    println(u32.(char.(byte)))\n    println(u32.(char.(65u8)))\n}",
        "233\n65\n",
    );
}

#[test]
fn a_char_is_tried_from_every_integer() {
    prints(
        "show(c ?char) {\n    match c {\n        .Some(c) => println(u32.(c)),\n        .None => println(\"none\"),\n    }\n}\npub main() {\n    show(char.tryFrom(0x1F600))\n    show(char.tryFrom(0xD800))\n    show(char.tryFrom(0xDFFF))\n    show(char.tryFrom(0xE000u16))\n    show(char.tryFrom(0x110000u32))\n    show(char.tryFrom(-1))\n    show(char.tryFrom(65u8))\n    show(char.tryFrom(66i8))\n    show(char.tryFrom(18446744073709551681u128))\n}",
        "128512\nnone\nnone\n57344\nnone\nnone\n65\n66\nnone\n",
    );
}

#[test]
fn a_char_is_narrowed_by_try_from_or_lossy() {
    prints(
        "show(b ?u8) {\n    match b {\n        .Some(b) => println(b),\n        .None => println(\"none\"),\n    }\n}\npub main() {\n    show(u8.tryFrom('é'))\n    show(u8.tryFrom('€'))\n    println(u8.lossy('€'))\n    println(u16.lossy('\\u{1F600}'))\n    println(i8.lossy('é'))\n}",
        "233\nnone\n172\n62976\n-23\n",
    );
}

#[test]
fn a_cast_of_a_char_that_can_lose_is_a_fault() {
    use super::enums::assert_faults;
    use typeck::TypeFaultTag::LossyCast;

    assert_faults("f() { a := u8.('a') }", &[LossyCast]);
    assert_faults("f(c char) { a := u16.(c) }", &[LossyCast]);
    assert_faults("f(n u32) { a := char.(n) }", &[LossyCast]);
    assert_faults("f(n u16) { a := char.(n) }", &[LossyCast]);
    assert_faults("f(n i8) { a := char.(n) }", &[LossyCast]);
    assert_faults("f() { a := char.(65) }", &[LossyCast]);
}
