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
