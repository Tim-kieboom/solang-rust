//! The whole text of a fault: the other tests name kinds only, and would not see a vague message.

use faults::DisplayErrorMode;

use crate::{Compiler, MemoryFileSystem, Mode};

/// The text of every fault of the crate made of `files`, with previews.
fn shown(files: &[(&str, &str)]) -> Vec<String> {
    let mut file_system = MemoryFileSystem::new();
    for (path, source) in files {
        file_system.file(*path, *source);
    }
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");

    compiler
        .faults()
        .iter()
        .map(|fault| {
            fault.display(
                compiler.ast_context().sources(),
                DisplayErrorMode::WITH_PREVIEW,
            )
        })
        .collect()
}

#[test]
fn a_wrong_argument_shows_the_parameter_that_asked_for_the_type() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "scale(by int) int => by\nf() int => scale(true)\n",
    )]);

    let expected = "\
Error[MismatchedTypes] at <crate>/src/lib.sol:2:18 - 22:
expected `int`, found `bool`
  1.│ scale(by int) int => by
    │          --- the parameter `by` is `int`
  2.│ f() int => scale(true)
    │                  ^^^^ this is `bool`
    └─────────────────────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_wrong_result_shows_the_return_type() {
    let shown = shown(&[("<crate>/src/lib.sol", "f() int => true\n")]);

    let expected = "\
Error[MismatchedTypes] at <crate>/src/lib.sol:1:12 - 16:
expected `int`, found `bool`
  1.│ f() int => true
    │     --- the result is `int`
    │            ^^^^ this is `bool`
    └─────────────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_change_of_an_immutable_local_shows_its_declaration() {
    let shown = shown(&[("<crate>/src/lib.sol", "f() {\n    x := 1\n    x = 2\n}\n")]);

    let expected = "\
Error[AssignToImmutable] at <crate>/src/lib.sol:3:5 - 6:
`x` is not `mut`, so it cannot be changed
  1.│ f() {
  2.│     x := 1
    │     - declared here without `mut`
  3.│     x = 2
    │     ^
  4.│ }
    └────────────
  = help: declare `x` as `mut`: `mut` (suggested)
";
    assert_eq!(shown, [expected]);
}

#[test]
fn an_unknown_field_names_the_type_that_was_searched() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "struct Point(x int)\nf(p Point) int => p.y\n",
    )]);

    let expected = "\
Error[UnknownItem] at <crate>/src/lib.sol:2:21 - 22:
`Point` has no `y`
  1.│ struct Point(x int)
  2.│ f(p Point) int => p.y
    │                     ^
    └───────────────────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn an_unmet_bound_shows_the_type_and_where_the_bound_is_written() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "trait Show { show(&this) int }\nstruct P(x int)\nshown<T: Show>(it T) {}\nf() { shown(P(x: 1)) }\n",
    )]);

    let expected = "\
Error[BoundNotMet] at <crate>/src/lib.sol:4:7 - 12:
`P` does not implement `Show`
  2.│ struct P(x int)
  3.│ shown<T: Show>(it T) {}
    │          ---- required by this bound
  4.│ f() { shown(P(x: 1)) }
    │       ^^^^^
    └─────────────────────────
  = help: implement `Show` for `P`: `P::impl Show {}` (suggested)
";
    assert_eq!(shown, [expected]);
}

#[test]
fn an_item_defined_twice_shows_both_places() {
    let shown = shown(&[("<crate>/src/lib.sol", "f() {}\ng() {}\nf() {}\n")]);

    let expected = "\
Error[DuplicateItem] at <crate>/src/lib.sol:3:1 - 4:
the value `f` is defined twice in this package; both can be seen from one file
  1.│ f() {}
    │ --- first defined here
  2.│ g() {}
  3.│ f() {}
    │ ^^^
    └────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_member_defined_twice_across_packages_shows_the_other_file() {
    let shown = shown(&[
        (
            "<crate>/src/lib.sol",
            "import crate.util.{Point}\nPoint::get(&this) {}\n",
        ),
        (
            "<crate>/src/util/util.sol",
            "pub struct Point()\nPoint::get(&this) {}\n",
        ),
    ]);

    let expected = "\
Error[DuplicateItem] at <crate>/src/lib.sol:2:1 - 18:
`get` is already a member of this type
  1.│ import crate.util.{Point}
  2.│ Point::get(&this) {}
    │ ^^^^^^^^^^^^^^^^^
    ├─ at <crate>/src/util/util.sol:2:1 - 18
  1.│ pub struct Point()
  2.│ Point::get(&this) {}
    │ ----------------- first defined here
    └───────────────────────────
";
    assert_eq!(shown, [expected]);
}

/// `Error[Name]: message` of the only fault of `source`: its header without the place.
fn header(source: &str) -> String {
    let shown = shown(&[("<crate>/src/lib.sol", source)]);
    assert_eq!(shown.len(), 1, "{shown:?}");
    let mut lines = shown[0].lines();
    let first = lines.next().unwrap_or_default();
    let name = first.split_once(" at ").map_or(first, |(name, _)| name);
    format!("{name}: {}", lines.next().unwrap_or_default())
}

#[test]
fn a_borrow_fault_names_the_variable() {
    assert_eq!(
        header("f() {\n    mut x := 1\n    a := &x\n    x = 2\n    b := *a\n}\n"),
        "Error[BorrowConflict]: `x` is at odds with a borrow that is still in use: a `&mut` is alone, and what is borrowed is not changed"
    );
    assert_eq!(
        header("f(p &str) {}\ng(s str) {\n    t := s\n    f(&s)\n}\n"),
        "Error[UseAfterMove]: `s` was moved and is used again"
    );
}

#[test]
fn a_fault_names_the_type_or_the_name_it_is_about() {
    let cases = [
        (
            "f(a int) {}\ng() { f(1, 2) }\n",
            "Error[UnexpectedArgument]: there is no parameter for this argument: there are 1",
        ),
        (
            "type A := A\n",
            "Error[TypeCycle]: the type `A` names itself",
        ),
        (
            "unsafe g() {}\nf() { g() }\n",
            "Error[UnsafeCall]: `g` is `unsafe`: it is called in an `unsafe` block",
        ),
        (
            "f(n int) int => match n {\n    1 => 1,\n}\n",
            "Error[NonExhaustiveMatch]: the `match` does not cover every value of `int`",
        ),
        (
            "struct P(x int)\nf() { p := P(1) }\n",
            "Error[StructPositionalArg]: the struct `P` takes named arguments only",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(header(source), expected, "{source}");
    }
}

#[test]
fn a_result_type_that_is_not_written_is_not_pointed_at() {
    let shown = shown(&[("<crate>/src/lib.sol", "f() {\n    return 1\n}\n")]);

    let expected = "\
Error[MismatchedTypes] at <crate>/src/lib.sol:2:12 - 13:
expected `none`, found an integer
  1.│ f() {
  2.│     return 1
    │            ^ this is an integer
  3.│ }
    └──────────────
  = note: the result is `none`
";
    assert_eq!(shown, [expected]);
}

/// `Name line:column text` for every fault of `source`: what the carets of its own span stand under.
fn marks(source: &str) -> Vec<String> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file("<crate>/src/lib.sol", source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiles");

    let lines: Vec<_> = source.lines().collect();
    compiler
        .faults()
        .iter()
        .map(|fault| {
            let shown = fault.display(compiler.ast_context().sources(), DisplayErrorMode::NONE);
            let name = shown
                .split_once('[')
                .and_then(|(_, rest)| rest.split_once(']'))
                .map_or("", |(name, _)| name);
            let span = fault.span();
            let line = lines[span.start.line - 1];
            let to = if span.start.line == span.end.line {
                span.end.offset
            } else {
                line.len()
            };
            let text = &line[span.start.offset..to];
            format!(
                "{name} {}:{} {text}",
                span.start.line,
                span.start.offset + 1
            )
        })
        .collect()
}

#[test]
fn a_fault_about_a_name_marks_the_name() {
    let cases: &[(&str, &[&str])] = &[
        (
            "struct P(x int)\nP::scale(&this) {}\nf(p P) { p.sclae() }\n",
            &["UnknownItem 3:12 sclae"],
        ),
        (
            "struct P(x int)\nf(p P) int => p.y\n",
            &["UnknownItem 2:17 y"],
        ),
        (
            "struct P(x int)\nf() { a := P(y: 1) }\n",
            &["UnknownItem 2:14 y"],
        ),
        ("g(a int) {}\nf() { g(b: 1) }\n", &["UnknownArgument 2:9 b"]),
        (
            "g(a int) {}\nf() { g(a: 1, a: 2) }\n",
            &["DuplicateArgument 2:15 a"],
        ),
        ("g(a int) {}\nf() { g() }\n", &["MissingArgument 2:7 g"]),
        (
            "struct P(x int)\nf() { a := P() }\n",
            &["MissingArgument 2:12 P"],
        ),
        ("unsafe g() {}\nf() { g() }\n", &["UnsafeCall 2:7 g"]),
        (
            "trait Show { show(&this) int }\nstruct P(x int)\nshown<T: Show>(it T) {}\nf() { shown(P(x: 1)) }\n",
            &["BoundNotMet 4:7 shown"],
        ),
        (
            "g<T>() {}\nf() { g<int, int>() }\n",
            &["TypeArgumentCount 2:7 g"],
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(marks(source), *expected, "{source}");
    }
}

#[test]
fn a_fault_about_a_value_marks_the_value() {
    let cases: &[(&str, &[&str])] = &[
        ("f() int => true\n", &["MismatchedTypes 1:12 true"]),
        ("f() int {\n    true\n}\n", &["MismatchedTypes 2:5 true"]),
        (
            "f(c bool) int => if c { 1 } else { true }\n",
            &["MismatchedTypes 1:36 true"],
        ),
        (
            "f() {\n    x := 1\n    x = 2\n}\n",
            &["AssignToImmutable 3:5 x"],
        ),
        (
            "struct P(x int)\nP::bump(&mut this) {}\nf(p P) { p.bump() }\n",
            &["AssignToImmutable 3:10 p"],
        ),
        (
            "f(n int) int => match n {\n    1 => 1,\n}\n",
            &["NonExhaustiveMatch 1:17 match n"],
        ),
        (
            "take(s str) {}\nf(s str) {\n    take(s)\n    take(s)\n}\n",
            &["UseAfterMove 4:10 s"],
        ),
        (
            "f() {\n    mut x := 1\n    a := &x\n    x = 2\n    b := *a\n}\n",
            &["BorrowConflict 4:5 x"],
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(marks(source), *expected, "{source}");
    }
}

#[test]
fn a_fault_of_an_impl_marks_the_trait_or_the_member() {
    let cases: &[(&str, &[&str])] = &[
        (
            "trait T { a(&this) int }\nstruct P(x int)\nP::impl T {}\n",
            &["MissingTraitMethod 3:9 T"],
        ),
        (
            "trait T {}\nstruct P(x int)\nP::impl T {}\nP::impl T {}\n",
            &["OverlappingImpl 4:9 T"],
        ),
        (
            "trait T {}\nstruct P(x int)\nP::impl T {\n    b(&this) {}\n}\n",
            &["UnknownTraitItem 4:5 b"],
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(marks(source), *expected, "{source}");
    }
}

#[test]
fn a_use_after_a_move_shows_where_it_moved_and_why_it_was_not_copied() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "f(s str) {\n    take(s)\n    take(s)\n}\ntake(s str) {}\n",
    )]);

    let expected = "\
Error[UseAfterMove] at <crate>/src/lib.sol:3:10 - 11:
`s` was moved and is used again
  1.│ f(s str) {
  2.│     take(s)
    │          - `s` is moved here
  3.│     take(s)
    │          ^ used here
  4.│ }
    └─────────────
  = note: `s` is moved, not copied: `str` is not `AutoClone`
  = help: copy it there: `.copy` (suggested)
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_move_in_a_loop_is_the_use_and_the_move() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "f(s str) {\n    for {\n        take(s)\n    }\n}\ntake(s str) {}\n",
    )]);

    let expected = "\
Error[UseAfterMove] at <crate>/src/lib.sol:3:14 - 15:
`s` was moved and is used again
  2.│     for {
  3.│         take(s)
    │              ^ moved here, in an earlier turn of the loop
  4.│     }
    └─────────────────
  = note: `s` is moved, not copied: `str` is not `AutoClone`
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_borrow_conflict_shows_the_borrow_and_its_later_use() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "f() {\n    mut x := 1\n    r := &x\n    x = 2\n    y := *r\n}\n",
    )]);

    let expected = "\
Error[BorrowConflict] at <crate>/src/lib.sol:4:5 - 6:
`x` is at odds with a borrow that is still in use: a `&mut` is alone, and what is borrowed is not changed
  2.│     mut x := 1
  3.│     r := &x
    │          -- borrowed here
  4.│     x = 2
    │     ^ changed here
  5.│     y := *r
    │          -- the borrow is used later here
  6.│ }
    └────────────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_move_of_what_is_borrowed_shows_the_borrow_and_its_later_use() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "f(s str) {\n    r := &s\n    take(s)\n    read(r)\n}\ntake(s str) {}\nread(s &str) {}\n",
    )]);

    let expected = "\
Error[MoveWhileBorrowed] at <crate>/src/lib.sol:3:10 - 11:
`s` is moved while it is borrowed
  1.│ f(s str) {
  2.│     r := &s
    │          -- borrowed here
  3.│     take(s)
    │          ^ moved here
  4.│     read(r)
    │          - the borrow is used later here
  5.│ }
    └─────────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_value_that_ends_while_borrowed_shows_the_borrow_and_the_end() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "f() {\n    a := 1\n    mut r := &a\n    {\n        x := 2\n        r = &x\n    }\n    y := *r\n}\n",
    )]);

    let expected = "\
Error[BorrowOutlivesValue] at <crate>/src/lib.sol:6:13 - 15:
`x` is referred to for longer than it lives
  5.│         x := 2
  6.│         r = &x
    │             ^^ borrowed here
  7.│     }
    │     - `x` ends here, while it is still borrowed
  8.│     y := *r
    │          -- the borrow is used later here
  9.│ }
    └────────────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_returned_borrow_of_a_local_shows_the_return_type_and_the_end() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "f(a &int) &int {\n    x := 1\n    return &x\n}\n",
    )]);

    let expected = "\
Error[BorrowOutlivesValue] at <crate>/src/lib.sol:3:12 - 14:
`x` is referred to for longer than it lives
  1.│ f(a &int) &int {
    │           ---- the result is used after the function ends
  2.│     x := 1
  3.│     return &x
    │            ^^ borrowed here
  4.│ }
    │ - `x` ends here, while it is still borrowed
    └──────────────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_lifetime_that_does_not_fit_shows_both_sides_of_the_signature() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "f(a &'a int, b &'b int, c &'b int) &'a int => b\n",
    )]);

    let expected = "\
Error[LifetimeMismatch] at <crate>/src/lib.sol:1:47 - 48:
the lifetimes do not fit: `b` is not said to live as long as is needed
  1.│ f(a &'a int, b &'b int, c &'b int) &'a int => b
    │              - what `b` borrows comes in here
    │                                    ------- the result has to live as long as this says
    │                                               ^ returned here
    └─────────────────────────────────────────────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_borrow_left_behind_a_parameter_names_the_parameter() {
    let shown = shown(&[(
        "<crate>/src/lib.sol",
        "f(out &mut &int) {\n    x := 1\n    *out = &x\n}\n",
    )]);

    let expected = "\
Error[BorrowOutlivesValue] at <crate>/src/lib.sol:3:12 - 14:
`x` is referred to for longer than it lives
  1.│ f(out &mut &int) {
    │   --- what is behind `out` is used after the function ends
  2.│     x := 1
  3.│     *out = &x
    │     ---- it leaves the function here
    │            ^^ borrowed here
  4.│ }
    │ - `x` ends here, while it is still borrowed
    └────────────────────
";
    assert_eq!(shown, [expected]);
}

#[test]
fn a_fault_about_a_function_marks_its_signature_and_not_its_block() {
    let cases: &[(&str, &[&str])] = &[
        (
            "f() int {\n    1\n}\nf() int {\n    2\n}\n",
            &["DuplicateItem 4:1 f() int"],
        ),
        ("f() {}\nf() => print(1)\n", &["DuplicateItem 2:1 f()"]),
        (
            "struct P(x int)\ntrait T { g(&this) }\nP::impl T {\n    g(&this, a int) {\n    }\n}\n",
            &["TraitItemMismatch 4:5 g"],
        ),
        (
            "pub str::shout(&this) int {\n    1\n}\n",
            &["OrphanMethod 1:1 pub str::shout(&this) int"],
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(marks(source), *expected, "{source}");
    }
}

#[test]
fn a_method_block_of_an_unknown_type_is_one_fault_at_its_name() {
    let cases: &[(&str, &[&str])] = &[
        ("Nope::get() {\n}\n", &["UnresolvedType 1:1 Nope"]),
        (
            "Nope::{\n    get(&this) {\n    }\n    set(&mut this) {\n    }\n}\n",
            &["UnresolvedType 1:1 Nope"],
        ),
        // two blocks are two places to fix
        (
            "Nope::a() {}\nNope::b() {}\n",
            &["UnresolvedType 1:1 Nope", "UnresolvedType 2:1 Nope"],
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(marks(source), *expected, "{source}");
    }
}

const CONTINUED: &str = "a line that starts with `.` continues the line above";

/// Whether some fault of the crate that `source` is has the note about a continued line.
fn says_the_line_is_continued(source: &str) -> bool {
    shown(&[("<crate>/src/lib.sol", source)])
        .iter()
        .any(|fault| fault.contains(CONTINUED))
}

#[test]
fn a_variant_that_continues_the_line_above_says_so() {
    assert!(says_the_line_is_continued(
        "enum Kind(Word(int), Other)\nf(x int) Kind {\n    y := x\n    .Word(y)\n}\n"
    ));
}

#[test]
fn an_unknown_variant_on_its_own_line_says_nothing_of_the_line_above() {
    assert!(!says_the_line_is_continued(
        "enum Kind(Word(int), Other)\nf() Kind => Kind.Missing\n"
    ));
    assert!(!says_the_line_is_continued(
        "f(x int) {\n    x\n    .missing()\n}\n"
    ));
}
