//! `T.lossy(x)` and `T.tryFrom(x)` between numbers (GRAMMAR 5.15, 5.21, 5.33).

use super::printing::prints;

#[test]
fn a_float_becomes_the_nearest_integer_towards_zero_that_the_type_has() {
    prints(
        "pub main() {\n    println(int.lossy(3.9))\n    println(int.lossy(-3.9))\n    println(u8.lossy(300.0))\n    println(u8.lossy(-1.0))\n    println(i8.lossy(-1000.0f32))\n    x := 0.0\n    println(int.lossy(x / x))\n    println(u128.lossy(1.0 / x) == u128.MAX)\n}",
        "3\n-3\n255\n0\n-128\n0\ntrue\n",
    );
}

#[test]
fn a_number_becomes_the_nearest_float() {
    // the last one is rounded once: through an `f64` it would come out lower
    prints(
        "pub main() {\n    n := 16777217\n    println(int.lossy(f32.lossy(n)))\n    println(int.lossy(f64.lossy(n)))\n    d := 16777217.0\n    println(int.lossy(f32.lossy(d)))\n    big := 9007199791611905u64\n    println(u64.lossy(f32.lossy(big)))\n}",
        "16777216\n16777217\n16777216\n9007200328482816\n",
    );
}

#[test]
fn an_integer_that_does_not_fit_is_none() {
    prints(
        "small(x ?u8) int => x.Some{ int.(it) }.else{ -1 }\nbyte(x ?i8) int => x.Some{ int.(it) }.else{ -1000 }\npub main() {\n    println(small(u8.tryFrom(255)))\n    println(small(u8.tryFrom(256)))\n    println(small(u8.tryFrom(-1)))\n    println(byte(i8.tryFrom(200u8)))\n    println(byte(i8.tryFrom(-128)))\n    println(u16.tryFrom(-1i8) is None)\n    println(i128.tryFrom(u128.MAX) is None)\n    println(uint.tryFrom(7i8) is Some(7))\n}",
        "255\n-1\n-1\n-1000\n-128\ntrue\ntrue\ntrue\n",
    );
}

#[test]
fn a_c_type_has_both_conversions() {
    prints(
        "import std.ffi.CShort\npub main() {\n    println(int.(CShort.lossy(70000)))\n    println(CShort.tryFrom(70000) is None)\n    println(CShort.tryFrom(70).Some{ int.(it) }.else{ 0 })\n    println(u8.tryFrom(CShort.lossy(-1)) is None)\n}",
        "4464\ntrue\n70\ntrue\n",
    );
}

#[test]
fn a_constant_can_be_made_by_a_checked_conversion() {
    prints(
        "const N u8 := u8.tryFrom(5).Some{it}.else{ 0 }\npub main() {\n    println(N)\n}",
        "5\n",
    );
}

#[test]
fn a_float_is_an_integer_only_when_it_is_one_exactly() {
    // the last two are one past the largest value, which rounds to the same float as it
    prints(
        "small(x ?u8) int => x.Some{ int.(it) }.else{ -1 }\npub main() {\n    println(small(u8.tryFrom(255.0)))\n    println(small(u8.tryFrom(1.5)))\n    println(small(u8.tryFrom(256.0)))\n    println(small(u8.tryFrom(-1.0f32)))\n    println(small(u8.tryFrom(-0.0)))\n    x := 0.0\n    println(int.tryFrom(x / x) is None)\n    println(u128.tryFrom(1.0f32 / 0.0f32) is None)\n    println(i64.tryFrom(9223372036854775808.0) is None)\n    println(u64.tryFrom(18446744073709551616.0) is None)\n}",
        "255\n-1\n-1\n-1\n0\ntrue\ntrue\ntrue\ntrue\n",
    );
}

#[test]
fn an_integer_is_a_float_only_when_the_float_holds_it() {
    prints(
        "pub main() {\n    println(f32.tryFrom(16777216) is None)\n    println(f32.tryFrom(16777217) is None)\n    println(f64.tryFrom(16777217) is None)\n    println(f64.tryFrom(u64.MAX) is None)\n    println(f64.tryFrom(i64.MAX) is None)\n    println(f64.tryFrom(i64.MIN) is None)\n    println(f32.tryFrom(u128.MAX) is None)\n}",
        "false\ntrue\nfalse\ntrue\ntrue\nfalse\ntrue\n",
    );
}

#[test]
fn a_float_is_narrower_only_when_nothing_is_lost() {
    // a NaN is one in both types
    prints(
        "pub main() {\n    println(f32.tryFrom(0.5) is None)\n    println(f32.tryFrom(0.1) is None)\n    x := 0.0\n    println(f32.tryFrom(x / x) is None)\n    println(f64.tryFrom(0.1f32) is None)\n}",
        "false\ntrue\nfalse\nfalse\n",
    );
}
