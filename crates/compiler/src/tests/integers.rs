//! Overflow of the integers (GRAMMAR 5.15) and their bytes.

use super::printing::prints;

#[test]
fn an_addition_says_whether_it_left_the_type() {
    prints(
        "pub main() {\n    println(i64.(5).checkedAdd(6) is Some(11))\n    top := i64.MAX\n    bottom := i64.MIN\n    println(top.checkedAdd(1) is None)\n    println(bottom.checkedAdd(-1) is None)\n    println(u8.(250).wrappingAdd(10))\n    println(u8.(250).saturatingAdd(10))\n    println(i8.(-100).saturatingAdd(-100))\n}",
        "true\ntrue\ntrue\n4\n255\n-128\n",
    );
}

#[test]
fn a_subtraction_goes_below_the_smallest() {
    prints(
        "pub main() {\n    println(u8.(3).checkedSub(4) is None)\n    println(u8.(3).wrappingSub(4))\n    println(uint.(0).saturatingSub(1))\n    println(i8.(-128).wrappingSub(1))\n    println(i32.(10).checkedSub(4) is Some(6))\n}",
        "true\n255\n0\n127\ntrue\n",
    );
}

#[test]
fn a_product_wraps() {
    prints(
        "pub main() {\n    top := u64.MAX\n    bottom := i64.MIN\n    println(top.wrappingMul(3))\n    println(bottom.checkedMul(-1) is None)\n    println(i8.(64).wrappingMul(2))\n    println(int.(7).checkedMul(6) is Some(42))\n}",
        "18446744073709551613\ntrue\n-128\ntrue\n",
    );
}

#[test]
fn an_overflowing_result_carries_the_wrapped_value() {
    prints(
        "import std.num.Overflowing\n\npub main() {\n    match u8.(200).overflowingAdd(100) {\n        Overflowing.Overflow(value) => println(value),\n        _ => println(\"fits\"),\n    }\n}",
        "44\n",
    );
}

#[test]
fn the_overflow_methods_are_constant() {
    prints(
        "const MIXED u64 := mixed(3)\n\nconst mixed(seed u64) u64 => seed.wrappingMul(0x0000_0100_0000_01b3)\n\npub main() {\n    println(MIXED)\n}",
        "3298534884633\n",
    );
}

#[test]
fn an_integer_gives_its_bytes_lowest_first() {
    prints(
        "pub main() {\n    bytes := u32.(0x01020304).toLeBytes()\n    for b in &bytes { println(*b) }\n    negative := i64.(-2).toLeBytes()\n    println(negative[0])\n    println(negative[7])\n}",
        "4\n3\n2\n1\n254\n255\n",
    );
}
