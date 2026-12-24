//! Methods on the primitives and on `str` (docs/PRELUDE.md 4, GRAMMAR 2.4): those `std` writes in sol, and those
//! a user's package adds.

use super::printing::prints;

#[test]
fn a_text_has_its_length_in_bytes() {
    prints(
        "pub main() {\n    text := \"héllo\"\n    println(text.len())\n    println(\"\".len())\n}",
        "6\n0\n",
    );
}

#[test]
fn a_text_is_empty_or_not_through_len() {
    prints(
        "pub main() {\n    println(\"\".isEmpty())\n    println(\"a\".isEmpty())\n    println(\"a\".isNotEmpty())\n}",
        "true\nfalse\ntrue\n",
    );
}

#[test]
fn a_signed_integer_has_an_absolute_value() {
    prints(
        "pub main() {\n    a := -7\n    b i64 := 3\n    c i8 := -2\n    println(a.abs())\n    println(b.abs())\n    println(c.abs())\n}",
        "7\n3\n2\n",
    );
}

#[test]
fn numbers_give_the_smaller_and_the_larger() {
    prints(
        "pub main() {\n    a u8 := 3\n    println(a.min(9))\n    println(a.max(9))\n    n := 5\n    println(n.min(-5))\n    println(n.max(-5))\n}",
        "3\n9\n-5\n5\n",
    );
}

#[test]
fn a_float_has_an_absolute_value_and_a_smaller_and_larger() {
    prints(
        "pub main() {\n    a := -1.5\n    b f32 := 2.0\n    println(a.abs() == 1.5)\n    println(a.min(0.0) == a)\n    println(b.max(1.0) == b)\n}",
        "true\ntrue\ntrue\n",
    );
}

#[test]
fn a_package_adds_a_method_to_a_primitive() {
    // GRAMMAR 5.26: a private method on a primitive is allowed
    prints(
        "int::double(this) int => this * 2\npub main() {\n    n := 21\n    println(n.double())\n}",
        "42\n",
    );
}
