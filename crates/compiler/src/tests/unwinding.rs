//! Unwinding (GRAMMAR 5.16, 5.30): a panic drops what is owned on its way out, in the reverse order of
//! declaration, one call after the other.

use interpreter::RunError;
use mir::AssertKind;

use super::differential::run_main;
use super::typeck_items::compiled;

/// `Noisy` says when it is dropped.
const NOISY: &str = "struct Noisy(id int)\nNoisy::impl Drop drop(&mut this) { println(this.id) }\nmake(id int) Noisy => Noisy(id: id)\ntake(value Noisy) {}\nboom(x u8) u8 => x + 1\n";

/// Runs `body` with `Noisy`, which panics: the drops it prints, what it writes to the error stream, and
/// how it ends.
#[track_caller]
fn unwinds(body: &str, error: RunError, drops: &[i64], errors: &str) {
    let source = format!("{NOISY}{body}");
    let (compiler, krate) = compiled(&source);
    assert!(
        compiler.faults().is_empty(),
        "{:?}\n{source}",
        compiler.faults()
    );
    let (mut output, mut written) = (Vec::new(), Vec::new());
    let result = run_main(&compiler, krate, &mut output, &mut written).expect("a `main`");
    let drops: String = drops.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(
        (
            result.map(|_| ()),
            String::from_utf8_lossy(&output).into_owned(),
            String::from_utf8_lossy(&written).into_owned(),
        ),
        (Err(error), drops, errors.to_string()),
        "{source}"
    );
}

const OVERFLOW: RunError = RunError::Panic(AssertKind::Overflow);

#[test]
fn a_failed_check_drops_the_locals_of_every_call() {
    unwinds(
        "f(p Noisy) {\n    c := make(3)\n    boom(255u8)\n    println(0)\n}\npub main() {\n    a := make(1)\n    b := make(2)\n    f(make(4))\n    println(0)\n}",
        OVERFLOW,
        &[3, 4, 2, 1],
        "",
    );
    unwinds(
        "pub main() {\n    a := make(1)\n    zero := 0\n    x := 1 / zero\n}",
        RunError::Panic(AssertKind::DivideByZero),
        &[1],
        "",
    );
}

#[test]
fn what_is_not_declared_yet_is_not_dropped() {
    unwinds(
        "pub main() {\n    a := make(1)\n    boom(255u8)\n    b := make(2)\n}",
        OVERFLOW,
        &[1],
        "",
    );
}

#[test]
fn a_moved_value_is_dropped_by_where_it_went() {
    unwinds(
        "eat(value Noisy) {\n    _ := boom(255u8)\n}\npub main() {\n    a := make(1)\n    eat(a)\n}",
        OVERFLOW,
        &[1],
        "",
    );
    unwinds(
        "f(c bool) {\n    a := make(1)\n    if c {\n        take(a)\n    }\n    _ := boom(255u8)\n}\npub main() {\n    f(true)\n}",
        OVERFLOW,
        &[1],
        "",
    );
    unwinds(
        "f(c bool) {\n    a := make(1)\n    if c {\n        take(a)\n    }\n    _ := boom(255u8)\n}\npub main() {\n    f(false)\n}",
        OVERFLOW,
        &[1],
        "",
    );
}

#[test]
fn a_panic_writes_its_message_and_unwinds() {
    unwinds(
        "pub main() {\n    a := make(1)\n    panic(\"broken\")\n}",
        RunError::Panicked,
        &[1],
        "broken\n",
    );
    unwinds(
        "pub main() {\n    a := make(1)\n    todo(\"later\")\n}",
        RunError::Panicked,
        &[1],
        "later\n",
    );
    unwinds(
        "pub main() {\n    a := make(1)\n    todo()\n}",
        RunError::Panicked,
        &[1],
        "not yet implemented\n",
    );
    unwinds(
        "pub main() {\n    a := make(1)\n    unreachable()\n}",
        RunError::Panicked,
        &[1],
        "entered unreachable code\n",
    );
}

#[test]
fn an_index_past_the_end_drops_the_array() {
    unwinds(
        "pub main() {\n    mut all := [dyn]Noisy.()\n    all.push(make(1))\n    all.push(make(2))\n    x := all[5].id\n}",
        RunError::Panicked,
        &[1, 2],
        "index out of range\n",
    );
}

/// `Bomb` panics when it is dropped.
const BOMB: &str =
    "struct Bomb(inside Noisy)\nBomb::impl Drop drop(&mut this) { _ := boom(255u8) }\n";

#[test]
fn a_panic_in_a_drop_drops_the_rest() {
    unwinds(
        &format!(
            "{BOMB}pub main() {{\n    a := make(1)\n    bomb := Bomb(inside: make(2))\n    println(0)\n}}"
        ),
        OVERFLOW,
        &[0, 2, 1],
        "",
    );
}

#[test]
fn a_panic_in_a_drop_while_unwinding_ends_the_run() {
    unwinds(
        &format!(
            "{BOMB}pub main() {{\n    a := make(1)\n    bomb := Bomb(inside: make(2))\n    panic(\"first\")\n}}"
        ),
        RunError::PanicInPanic,
        &[],
        "first\n",
    );
}

/// `Fuse` says when it is dropped, and the one numbered 2 then panics.
const FUSE: &str = "struct Fuse(id int)\nFuse::impl Drop drop(&mut this) {\n    println(this.id)\n    if this.id == 2 {\n        _ := boom(255u8)\n    }\n}\n";

#[test]
fn the_fields_after_one_whose_drop_panics_are_dropped() {
    unwinds(
        &format!(
            "{FUSE}struct Three(first Fuse, second Fuse, third Fuse)\npub main() {{\n    a := make(9)\n    three := Three(first: Fuse(id: 1), second: Fuse(id: 2), third: Fuse(id: 3))\n}}"
        ),
        OVERFLOW,
        &[1, 2, 3, 9],
        "",
    );
}

#[test]
fn the_elements_after_one_whose_drop_panics_are_dropped() {
    unwinds(
        &format!(
            "{FUSE}pub main() {{\n    a := make(9)\n    mut all := [dyn]Fuse.()\n    all.push(Fuse(id: 1))\n    all.push(Fuse(id: 2))\n    all.push(Fuse(id: 3))\n}}"
        ),
        OVERFLOW,
        &[1, 2, 3, 9],
        "",
    );
}
