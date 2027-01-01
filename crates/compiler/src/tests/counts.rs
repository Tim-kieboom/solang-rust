//! The counts of the stages (benchmark plan, step 1): numbers that do not depend on the machine, each held to
//! a limit, so that a change which makes one grow faster than its input fails here.

use std::fmt::Write;
use std::sync::OnceLock;

use super::printing::compiled;
use crate::Counts;

/// What compiling `source` and running its `main` counted, `std` included.
#[track_caller]
fn counts(source: &str) -> Counts {
    let (compiler, krate) = compiled(source);
    assert!(
        compiler.faults().is_empty(),
        "{:?}\n{source}",
        compiler.faults()
    );
    let ran = compiler.run_main(krate, &mut Vec::new(), &mut Vec::new());
    assert!(matches!(ran, Some(Ok(_))), "{ran:?}\n{source}");
    compiler.counts()
}

/// `main` with `body`, after `items`.
fn program(items: &str, body: &str) -> String {
    format!("{items}\npub main() {{\n{body}}}\n")
}

/// `main` as one long body: `n` locals, each used by the next, with a branch now and then.
fn long_body(n: usize) -> String {
    let mut body = String::from("    mut x0 := 0\n");
    for i in 1..n {
        writeln!(body, "    mut x{i} := x{} + 1", i - 1).unwrap();
        if i % 4 == 0 {
            writeln!(body, "    if x{i} > 1000 {{\n        x{i} = 0\n    }}").unwrap();
        }
    }
    writeln!(body, "    println(x{})", n - 1).unwrap();
    program("", &body)
}

/// `n` structs, each with its impl of one trait, each called from `main`.
fn impls(n: usize) -> String {
    let mut items = String::from("trait Count {\n    count(&this) int\n}\n");
    let mut body = String::from("    mut total := 0\n");
    for i in 0..n {
        writeln!(items, "struct S{i}(v int)").unwrap();
        writeln!(items, "S{i}::impl Count count(&this) int => this.v + {i}").unwrap();
        writeln!(body, "    total += S{i}(v: 1).count()").unwrap();
    }
    body.push_str("    println(total)\n");
    program(&items, &body)
}

/// `n` traits, each with one impl and one method, each called from `main`.
fn traits(n: usize) -> String {
    let mut items = String::new();
    let mut body = String::from("    mut total := 0\n");
    for i in 0..n {
        writeln!(items, "trait Get{i} {{\n    get{i}(&this) int\n}}").unwrap();
        writeln!(items, "struct S{i}(v int)").unwrap();
        writeln!(items, "S{i}::impl Get{i} get{i}(&this) int => this.v + {i}").unwrap();
        writeln!(body, "    total += S{i}(v: 1).get{i}()").unwrap();
    }
    body.push_str("    println(total)\n");
    program(&items, &body)
}

/// One value of wrappers nested `n` deep, given to a template.
fn deep_type(n: usize) -> String {
    let items = "struct Wrap<T>(value T)\nsame<T>(x T) T => x\n";
    let value = (0..n).fold("1".to_owned(), |inner, _| format!("Wrap(value: {inner})"));
    program(items, &format!("    w := same({value})\n"))
}

/// A chain of `n` structs, each holding the one before and a `[dyn]int`, the first with `Drop`, a local of each
/// in `main` (N4).
fn drops(n: usize) -> String {
    let mut items =
        String::from("struct D0(v [dyn]int)\nD0::impl Drop drop(&mut this) { this.v.push(0) }\n");
    let mut body = String::from("    d0 := D0(v: [dyn]int.())\n");
    for i in 1..n {
        let before = i - 1;
        writeln!(items, "struct D{i}(inner D{before}, v [dyn]int)").unwrap();
        writeln!(body, "    d{i} := D{i}(inner: d{before}, v: [dyn]int.())").unwrap();
    }
    program(&items, &body)
}

/// `n` small functions, each called once from `main`, whose temporaries are in use only around their call.
fn calls(n: usize) -> String {
    let mut items = String::new();
    let mut body = String::from("    mut total := 0\n");
    for i in 0..n {
        writeln!(items, "add{i}(x int) int => x + {i}").unwrap();
        writeln!(body, "    total += add{i}(1)").unwrap();
    }
    body.push_str("    println(total)\n");
    program(&items, &body)
}

/// A chain of `n` templates, each calling the next from a `const if` on its type parameter, so that each is
/// typed for its instance (N3).
fn templates(n: usize) -> String {
    let mut items = format!("t{n}<T>() &'static str => T.type.name()\n");
    for i in (0..n).rev() {
        let next = i + 1;
        writeln!(
            items,
            "t{i}<T>() &'static str => const if sizeOf<T>() > 0 {{ t{next}<T>() }} else {{ \"none\" }}"
        )
        .unwrap();
    }
    program(&items, "    println(t0<u8>())\n")
}

/// A loop of `n` turns.
fn looped(n: usize) -> String {
    program(
        "",
        &format!(
            "    mut total := 0\n    for i in 0..{n} {{\n        total += i\n    }}\n    println(total)\n"
        ),
    )
}

/// One template called with `n` types: wrappers nested 1 to `n` deep.
fn nested_types(n: usize) -> String {
    let items = "struct Wrap<T>(value T)\nsame<T>(x T) T => x\n";
    let mut body = String::new();
    for depth in 1..=n {
        let value = (0..depth).fold("1".to_owned(), |inner, _| format!("Wrap(value: {inner})"));
        writeln!(body, "    w{depth} := same({value})").unwrap();
    }
    program(items, &body)
}

/// What `std` and an empty `main` count, worked out once.
fn base() -> &'static Counts {
    static BASE: OnceLock<Counts> = OnceLock::new();
    BASE.get_or_init(|| counts(&program("", "")))
}

/// The count `of` for the shape at `n` and at `4n`, less what `std` and an empty `main` count.
fn grown(shape: fn(usize) -> String, n: usize, of: fn(&Counts) -> u64) -> (u64, u64) {
    let at = |size| of(&counts(&shape(size))).saturating_sub(of(base()));
    (at(n), at(4 * n))
}

/// The count at `4n` is at most `ratio` times that at `n`: about 4 for what grows with its input.
#[track_caller]
fn grows_at_most(shape: fn(usize) -> String, n: usize, of: fn(&Counts) -> u64, ratio: u64) {
    let (small, large) = grown(shape, n, of);
    assert!(small > 0, "nothing was counted at {n}");
    assert!(
        large <= ratio * small,
        "{large} at {}, {small} at {n}: more than {ratio} times",
        4 * n
    );
}

#[test]
fn a_chain_of_templates_takes_a_round_for_each_link() {
    // N3: each round finds the next link; a fix that types instances as they are found brings this down
    let links = 4;
    let counts = counts(&templates(links));
    assert!(counts.rounds > 0, "{counts:?}");
    assert!(counts.rounds <= links as u32 + 1, "{counts:?}");
    // the crate is built again once each round, `std`, which has no missing instance, only once
    assert!(counts.built_of("app") <= counts.rounds + 1, "{counts:?}");
    assert_eq!(counts.built_of("std"), 1, "{counts:?}");
}

#[test]
fn a_program_without_templates_takes_no_round() {
    let counts = counts(&looped(3));
    assert_eq!(counts.rounds, 0, "{counts:?}");
    assert_eq!(counts.built_of("app"), 1, "{counts:?}");
}

#[test]
fn instances_grow_with_the_types_a_template_is_used_with() {
    grows_at_most(nested_types, 4, |counts| counts.instances, 4);
}

#[test]
fn the_impls_trait_queries_visit_grow_with_the_impls() {
    // Y6: each query collects every impl of every crate, so this is quadratic once the impls outnumber those
    // of `std`; at this size it is not yet
    grows_at_most(impls, 4, |counts| counts.impls_visited, 5);
}

#[test]
fn a_trait_query_visits_only_the_impls_that_could_answer_it() {
    // Y6: a query about one trait, or one method name, looks at the impls of that trait, not at every impl of
    // every crate, so that impls of other traits cost it nothing
    grows_at_most(traits, 50, |counts| counts.impls_visited, 5);
}

#[test]
fn what_needs_a_drop_is_worked_out_once_for_each_type() {
    // N4: whether a struct needs a drop asks it of each field, and what is asked of a field was asked of it
    // before, so a chain of structs is linear once the answers are kept
    grows_at_most(drops, 8, |counts| counts.impls_visited, 5);
}

#[test]
fn what_a_nested_type_has_is_worked_out_once_for_each_type() {
    grows_at_most(deep_type, 8, |counts| counts.impls_visited, 5);
}

#[test]
fn monomorphization_works_out_the_drop_of_each_type_once() {
    // N4: a drop of a struct asks whether each field needs one, and which `drop` a type has; the answers for a
    // type are the same each time
    grows_at_most(drops, 8, |counts| counts.drop_lookups, 5);
}

#[test]
fn the_move_analysis_forgets_a_moved_local_that_nothing_mentions_again() {
    // each struct of the chain is moved into the next and never named again: what is carried is what may still
    // be used
    grows_at_most(drops, 8, |counts| counts.moves_carried, 5);
}

#[test]
fn the_move_analysis_walks_each_block_about_once() {
    // its blocks are walked in an order where those before a block come first: only a loop walks one again
    grows_at_most(drops, 8, |counts| counts.moves_walked, 5);
}

#[test]
fn the_borrowck_dataflow_walks_each_block_about_once() {
    grows_at_most(drops, 8, |counts| counts.borrowck_visits, 5);
}

#[test]
fn the_borrowck_dataflow_grows_with_the_body() {
    grows_at_most(long_body, 8, |counts| counts.borrowck_visits, 5);
}

#[test]
fn the_move_analysis_carries_what_is_in_use_not_every_local() {
    // a block starts with what is moved or empty there; the locals that are not in use yet, or no longer, are
    // left out, so a long body of short-lived temporaries is linear
    grows_at_most(calls, 8, |counts| counts.moves_carried, 5);
}

#[test]
fn the_steps_of_a_run_grow_with_the_turns_of_its_loop() {
    grows_at_most(looped, 10, |counts| counts.steps, 4);
}
