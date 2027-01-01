//! `<const N uint>` of impls and functions (GRAMMAR 3): a `[N]T` of any length.

use super::printing::prints;

#[test]
fn a_function_takes_an_array_of_any_length() {
    prints(
        "count<const N uint>(xs &[N]int) uint => xs.len()\nfirst<T: AutoClone, const N uint>(xs &[N]T) T => xs[0]\npub main() {\n    println(count(&[1, 2, 3]))\n    println(count(&[7]))\n    println(first(&[true, false]))\n}",
        "3\n1\ntrue\n",
    );
}

#[test]
fn an_impl_is_for_every_length() {
    prints(
        "trait Total { total(&this) int }\n<const N uint> [N]int::impl Total {\n    total(&this) int {\n        mut sum := 0\n        for index in 0..this.len() {\n            sum += this[index]\n        }\n        sum\n    }\n}\npub main() {\n    println([1, 2, 3].total())\n    println([4].total())\n}",
        "6\n4\n",
    );
}

#[test]
fn a_fixed_array_is_debugged() {
    prints(
        "pub main() {\n    a := [1, 2, 3]\n    println(f\"{a:?}\")\n    b := [\"x\"]\n    println(f\"{b:?}\")\n}",
        "[1, 2, 3]\n[\"x\"]\n",
    );
}
