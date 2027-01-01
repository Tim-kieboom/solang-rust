//! `Cell` of `std.cell` (GRAMMAR 5.20): a value that is changed through a `&`.

use interpreter::RunError;

use super::{differential::run_main, printing::prints, typeck_items::compiled};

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

#[test]
fn a_ref_cell_lends_what_it_holds() {
    prints(
        "import std.cell.RefCell\npub main() {\n    names := RefCell.([dyn]str.())\n    {\n        mut lent := names.borrowMut()\n        lent.push(\"sol\".copy)\n        lent.push(\"gol\".copy)\n    }\n    first := names.borrow()\n    second := names.borrow()\n    println(first.len() + second.len())\n    println(&(*first)[0])\n}",
        "4\nsol\n",
    );
    prints(
        "import std.cell.RefCell\nbump(count &RefCell<int>) {\n    *count.borrowMut() += 1\n}\npub main() {\n    count := RefCell.(0)\n    bump(&count)\n    bump(&count)\n    println(*count.borrow())\n    println(count.replace(9))\n    println(count.intoInner())\n}",
        "2\n2\n9\n",
    );
}

#[test]
fn a_ref_cell_panics_when_lent_twice_to_write() {
    for (first, second) in [
        ("borrowMut", "borrowMut"),
        ("borrowMut", "borrow"),
        ("borrow", "borrowMut"),
    ] {
        let source = format!(
            "import std.cell.RefCell\npub main() {{\n    count := RefCell.(0)\n    held := count.{first}()\n    other := count.{second}()\n    println(*held + *other)\n}}"
        );
        let (compiler, krate) = compiled(&source);
        assert!(compiler.faults().is_empty(), "{:?}", compiler.faults());
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let result = run_main(&compiler, krate, &mut output, &mut errors).expect("a `main`");
        assert_eq!(result.map(|_| ()), Err(RunError::Panicked), "{source}");
    }
}

#[test]
fn a_ref_cell_is_not_moved_while_it_is_lent() {
    faults_of(
        "import std.cell.RefCell\ntake(cell RefCell<int>) {}\nf() {\n    count := RefCell.(0)\n    held := count.borrow()\n    take(count)\n    println(*held)\n}",
        &["MoveWhileBorrowed"],
    );
}

#[test]
fn a_reference_written_into_a_ref_cell_outlives_it() {
    faults_of(
        "import std.cell.RefCell\nf() {\n    long := 1\n    cell := RefCell.(&long)\n    {\n        short := 2\n        mut lent := cell.borrowMut()\n        *lent = &short\n    }\n    println(**cell.borrow())\n}",
        &["BorrowOutlivesValue"],
    );
}

#[test]
fn a_reference_out_of_a_guard_ends_with_it() {
    faults_of(
        "import std.cell.RefCell\nf() {\n    count := RefCell.(0)\n    seen := {\n        lent := count.borrow()\n        &*lent\n    }\n    println(*seen)\n}",
        &["BorrowOutlivesValue"],
    );
}
