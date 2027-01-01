//! `Cell` of `std.cell` (GRAMMAR 5.20): a value that is changed through a `&`.

use super::{printing::prints, typeck_items::compiled};

#[track_caller]
fn faults_of(source: &str, expected: &[&str]) {
    let (compiler, _) = compiled(&format!("import std.cell.Cell\n{source}"));
    let found: Vec<_> = compiler.faults().iter().map(|fault| fault.name()).collect();
    assert_eq!(found, expected, "{source}");
}

#[test]
fn a_cell_is_changed_through_a_shared_reference() {
    prints(
        "import std.cell.Cell\nbump(count &Cell<int>) {\n    count.set(count.get() + 1)\n}\npub main() {\n    count := Cell.(0)\n    bump(&count)\n    bump(&count)\n    println(count.get())\n    println(count.replace(9))\n    println(count.get())\n}",
        "2\n2\n9\n",
    );
}

#[test]
fn a_cell_owns_what_it_holds() {
    prints(
        "import std.cell.Cell\npub main() {\n    name := Cell.(\"old\".copy)\n    name.set(\"mid\".copy)\n    println(name.replace(\"new\".copy))\n    println(name.intoInner())\n}",
        "mid\nnew\n",
    );
}

#[test]
fn closures_share_a_cell() {
    prints(
        "import std.cell.Cell\npub main() {\n    seen := Cell.(0)\n    mark := Fn{=> seen.set(seen.get() + 1)}\n    read := Fn{=> seen.get()}\n    mark()\n    mark()\n    println(read())\n}",
        "2\n",
    );
}

#[test]
fn a_cell_is_read_again_after_it_is_written_elsewhere() {
    prints(
        "import std.cell.Cell\nstruct Pair(value Cell<int>)\nboth(left &Pair, right &Pair) int {\n    before := left.value.get()\n    right.value.set(10)\n    before + left.value.get()\n}\npub main() {\n    pair := Pair(value: Cell.(1))\n    println(both(&pair, &pair))\n}",
        "11\n",
    );
}

#[test]
fn a_reference_put_in_a_cell_outlives_it() {
    faults_of(
        "f() {\n    long := 1\n    cell := Cell.(&long)\n    {\n        short := 2\n        cell.set(&short)\n    }\n    println(*cell.get())\n}",
        &["BorrowOutlivesValue"],
    );
    faults_of(
        "store(cell &Cell<&int>) {\n    local := 1\n    cell.set(&local)\n}",
        &["BorrowOutlivesValue"],
    );
    faults_of(
        "store(cell &Cell<&int>, value &int) {\n    cell.set(value)\n}",
        &["LifetimeMismatch"],
    );
}
