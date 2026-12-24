//! THIR to MIR, end to end: source in, the printed MIR out. Operators with the checks of GRAMMAR 5.15,
//! assignments, calls and control flow (GRAMMAR 5.4 to 5.6), with `match` on literals.

use crate::tests::typeck_items::compiled;

/// The MIR of `source`, printed.
fn assert_mir(source: &str, expected: &str) {
    let (compiler, krate) = compiled(source);
    let mir = compiler
        .crate_data(krate)
        .and_then(|data| data.mir())
        .expect("lowered");
    let text = mir::visualize::mir_to_code(mir, compiler.crates());
    assert_eq!(text, expected, "{source}\n{text}");
}

#[test]
fn an_addition_is_checked_for_overflow() {
    assert_mir(
        r#"add(a int, b int) int => a + b"#,
        r#"add => {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    _3 bool
    bb0: {
        _3 = overflows(_1 + _2)
        assert(!_3, Overflow) -> bb1
    }
    bb1: {
        _0 = _1 + _2
        return
    }
}
"#,
    );
}

#[test]
fn a_signed_division_is_checked_for_zero_and_overflow() {
    assert_mir(
        r#"f(a int, b int) int {
    c := a * b
    c / b
}"#,
        r#"f => {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    _3 int                                  // c
    _4 bool
    _5 bool
    _6 bool
    bb0: {
        _4 = overflows(_1 * _2)
        assert(!_4, Overflow) -> bb1
    }
    bb1: {
        _3 = _1 * _2
        _5 = _2 == 0int
        assert(!_5, DivideByZero) -> bb2
    }
    bb2: {
        _6 = overflows(_3 / _2)
        assert(!_6, Overflow) -> bb3
    }
    bb3: {
        _0 = _3 / _2
        return
    }
}
"#,
    );
}

#[test]
fn an_unsigned_remainder_is_only_checked_for_zero() {
    assert_mir(
        r#"f(a uint, b uint) uint => a % b"#,
        r#"f => {
    _0 uint
    _1 uint                                 // a
    _2 uint                                 // b
    _3 bool
    bb0: {
        _3 = _2 == 0uint
        assert(!_3, DivideByZero) -> bb1
    }
    bb1: {
        _0 = _1 % _2
        return
    }
}
"#,
    );
}

#[test]
fn floats_and_comparisons_have_no_checks() {
    assert_mir(
        r#"f(a f64, b f64) bool => a / b < a"#,
        r#"f => {
    _0 bool
    _1 f64                                  // a
    _2 f64                                  // b
    _3 f64
    bb0: {
        _3 = _1 / _2
        _0 = _3 < _1
        return
    }
}
"#,
    );
}

/// A negated literal is one constant: there is nothing to check.
#[test]
fn negations_and_shifts() {
    assert_mir(
        r#"f(a int, b int) int {
    c := -a
    d := -5
    e := !true
    c << b
}"#,
        r#"f => {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    _3 int                                  // c
    _4 bool
    _5 int                                  // d
    _6 bool                                 // e
    _7 bool
    bb0: {
        _4 = overflows(-_1)
        assert(!_4, Overflow) -> bb1
    }
    bb1: {
        _3 = -_1
        _5 = -5int
        _6 = !true
        _7 = overflows(_3 << _2)
        assert(!_7, ShiftOverflow) -> bb2
    }
    bb2: {
        _0 = _3 << _2
        return
    }
}
"#,
    );
}

#[test]
fn assignments_write_their_place() {
    assert_mir(
        r#"f(a int) {
    mut x := a
    x = 2
    x += a
    _ := a
}"#,
        r#"f => {
    _0 none
    _1 int                                  // a
    mut _2 int                              // x
    _3 bool
    bb0: {
        _2 = _1
        _2 = 2int
        _3 = overflows(_2 + _1)
        assert(!_3, Overflow) -> bb1
    }
    bb1: {
        _2 = _2 + _1
        _0 = ()
        return
    }
}
"#,
    );
}

#[test]
fn arguments_go_to_their_parameters() {
    assert_mir(
        r#"keep(a int, b int) int => a
f(x int) int => keep(b: x, a: keep(x, 1))"#,
        r#"keep => {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    bb0: {
        _0 = _1
        return
    }
}
f => {
    _0 int
    _1 int                                  // x
    _2 int
    bb0: {
        _2 = keep(_1, 1int) -> bb1
    }
    bb1: {
        _0 = keep(_2, _1) -> bb2
    }
    bb2: {
        return
    }
}
"#,
    );
}

/// The left operand is the `x` from before the block writes it.
#[test]
fn an_operand_is_read_before_what_comes_after_it() {
    assert_mir(
        r#"f(a int) int {
    mut x := a
    x + {
        x = 2
        x
    }
}"#,
        r#"f => {
    _0 int
    _1 int                                  // a
    mut _2 int                              // x
    _3 int
    _4 int
    _5 bool
    bb0: {
        _2 = _1
        _3 = _2
        _2 = 2int
        _4 = _2
        _5 = overflows(_3 + _4)
        assert(!_5, Overflow) -> bb1
    }
    bb1: {
        _0 = _3 + _4
        return
    }
}
"#,
    );
}

#[test]
fn a_body_that_cannot_be_lowered_is_left_out() {
    assert_mir(
        r#"branches(a &str) int => match a { "a" => 1, _ => 2 }
one() int => 1
unknown() int => nope()"#,
        r#"one => {
    _0 int
    bb0: {
        _0 = 1int
        return
    }
}
"#,
    );
}

#[test]
fn both_branches_of_an_if_write_its_value() {
    assert_mir(
        r#"f(c bool) int => if c { 1 } else { 2 }"#,
        r#"f => {
    _0 int
    _1 bool                                 // c
    bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    bb1: {
        _0 = 1int
        goto bb3
    }
    bb2: {
        _0 = 2int
        goto bb3
    }
    bb3: {
        return
    }
}
"#,
    );
}

#[test]
fn an_if_without_else_goes_on_when_false() {
    assert_mir(
        r#"f(c bool) {
    mut x := 0
    if c { x = 1 }
    x = 2
}"#,
        r#"f => {
    _0 none
    _1 bool                                 // c
    mut _2 int                              // x
    bb0: {
        _2 = 0int
        switch _1 { false => bb2, _ => bb1 }
    }
    bb1: {
        _2 = 1int
        goto bb2
    }
    bb2: {
        _2 = 2int
        _0 = ()
        return
    }
}
"#,
    );
}

#[test]
fn a_loop_is_left_by_its_break_and_repeated_by_continue() {
    assert_mir(
        r#"f(c bool) int {
    for {
        if c { continue }
        break 3
    }
}"#,
        r#"f => {
    _0 int
    _1 bool                                 // c
    bb0: {
        goto bb1
    }
    bb1: {
        switch _1 { false => bb3, _ => bb2 }
    }
    bb2: {
        goto bb1
    }
    bb3: {
        _0 = 3int
        goto bb4
    }
    bb4: {
        return
    }
}
"#,
    );
}

#[test]
fn a_condition_loop_tests_before_each_round() {
    assert_mir(
        r#"f() int {
    mut i := 0
    for i < 10 { i += 1 }
    i
}"#,
        r#"f => {
    _0 int
    mut _1 int                              // i
    _2 bool
    _3 bool
    bb0: {
        _1 = 0int
        goto bb1
    }
    bb1: {
        _2 = _1 < 10int
        switch _2 { false => bb3, _ => bb2 }
    }
    bb2: {
        _3 = overflows(_1 + 1int)
        assert(!_3, Overflow) -> bb4
    }
    bb3: {
        goto bb6
    }
    bb4: {
        _1 = _1 + 1int
        goto bb5
    }
    bb5: {
        goto bb1
    }
    bb6: {
        _0 = _1
        return
    }
}
"#,
    );
}

#[test]
fn a_return_leaves_at_once() {
    assert_mir(
        r#"f(c bool) int {
    if c { return 1 }
    2
}"#,
        r#"f => {
    _0 int
    _1 bool                                 // c
    bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    bb1: {
        _0 = 1int
        return
    }
    bb2: {
        _0 = 2int
        return
    }
}
"#,
    );
}

#[test]
fn nothing_follows_an_if_whose_branches_both_leave() {
    assert_mir(
        r#"f(c bool) int {
    if c { return 1 } else { return 2 }
}"#,
        r#"f => {
    _0 int
    _1 bool                                 // c
    bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    bb1: {
        _0 = 1int
        return
    }
    bb2: {
        _0 = 2int
        return
    }
}
"#,
    );
}

#[test]
fn what_comes_after_a_return_is_not_lowered() {
    assert_mir(
        r#"f() int {
    return 1
    2
}"#,
        r#"f => {
    _0 int
    bb0: {
        _0 = 1int
        return
    }
}
"#,
    );
}

#[test]
fn and_only_reads_the_right_side_when_the_left_is_true() {
    assert_mir(
        r#"f(a bool, b bool) bool => a && b"#,
        r#"f => {
    _0 bool
    _1 bool                                 // a
    _2 bool                                 // b
    bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    bb1: {
        _0 = _2
        goto bb3
    }
    bb2: {
        _0 = false
        goto bb3
    }
    bb3: {
        return
    }
}
"#,
    );
}

#[test]
fn or_only_reads_the_right_side_when_the_left_is_false() {
    assert_mir(
        r#"f(a bool, b bool) bool => a || b"#,
        r#"f => {
    _0 bool
    _1 bool                                 // a
    _2 bool                                 // b
    bb0: {
        switch _1 { false => bb1, _ => bb2 }
    }
    bb1: {
        _0 = _2
        goto bb3
    }
    bb2: {
        _0 = true
        goto bb3
    }
    bb3: {
        return
    }
}
"#,
    );
}

#[test]
fn a_call_that_never_returns_has_no_block_after_it() {
    assert_mir(
        r#"die() never => die()
f(c bool) int => if c { die() } else { 1 }"#,
        r#"die => {
    _0 never
    bb0: {
        _0 = die()
    }
}
f => {
    _0 int
    _1 bool                                 // c
    bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    bb1: {
        _0 = die()
    }
    bb2: {
        _0 = 1int
        goto bb3
    }
    bb3: {
        return
    }
}
"#,
    );
}

#[test]
fn a_literal_arm_is_a_switch() {
    assert_mir(
        r#"f(a int) int => match a { 0 => 1, _ => 2 }"#,
        r#"f => {
    _0 int
    _1 int                                  // a
    bb0: {
        switch _1 { 0int => bb1, _ => bb2 }
    }
    bb1: {
        _0 = 1int
        goto bb3
    }
    bb2: {
        _0 = 2int
        goto bb3
    }
    bb3: {
        return
    }
}
"#,
    );
}

#[test]
fn literals_joined_by_or_share_one_switch() {
    assert_mir(
        r#"f(a int) int => match a { 1 | 2 => 1, _ => 2 }"#,
        r#"f => {
    _0 int
    _1 int                                  // a
    bb0: {
        switch _1 { 1int => bb1, 2int => bb1, _ => bb2 }
    }
    bb1: {
        _0 = 1int
        goto bb3
    }
    bb2: {
        _0 = 2int
        goto bb3
    }
    bb3: {
        return
    }
}
"#,
    );
}

#[test]
fn what_no_arm_matches_is_unreachable() {
    assert_mir(
        r#"f(a bool) int => match a { true => 1, false => 2 }"#,
        r#"f => {
    _0 int
    _1 bool                                 // a
    bb0: {
        switch _1 { true => bb1, _ => bb2 }
    }
    bb1: {
        _0 = 1int
        goto bb3
    }
    bb2: {
        switch _1 { false => bb4, _ => bb5 }
    }
    bb3: {
        return
    }
    bb4: {
        _0 = 2int
        goto bb3
    }
    bb5: {
        unreachable
    }
}
"#,
    );
}

#[test]
fn a_range_compares_with_both_ends() {
    assert_mir(
        r#"f(a int) int => match a { 1..=9 => 1, 10..20 => 2, _ => 3 }"#,
        r#"f => {
    _0 int
    _1 int                                  // a
    _2 bool
    _3 bool
    _4 bool
    _5 bool
    bb0: {
        _2 = _1 >= 1int
        switch _2 { false => bb2, _ => bb1 }
    }
    bb1: {
        _3 = _1 <= 9int
        switch _3 { false => bb2, _ => bb3 }
    }
    bb2: {
        _4 = _1 >= 10int
        switch _4 { false => bb6, _ => bb5 }
    }
    bb3: {
        _0 = 1int
        goto bb4
    }
    bb4: {
        return
    }
    bb5: {
        _5 = _1 < 20int
        switch _5 { false => bb6, _ => bb7 }
    }
    bb6: {
        _0 = 3int
        goto bb4
    }
    bb7: {
        _0 = 2int
        goto bb4
    }
}
"#,
    );
}

#[test]
fn names_are_bound_before_the_guard_is_tested() {
    assert_mir(
        r#"f(a int) int => match a { n if n > 0 => n, m @ 0 => m, other => other }"#,
        r#"f => {
    _0 int
    _1 int                                  // a
    _2 int                                  // n
    _3 bool
    _4 int                                  // m
    _5 int                                  // other
    bb0: {
        _2 = _1
        _3 = _2 > 0int
        switch _3 { false => bb2, _ => bb1 }
    }
    bb1: {
        _0 = _2
        goto bb3
    }
    bb2: {
        switch _1 { 0int => bb4, _ => bb5 }
    }
    bb3: {
        return
    }
    bb4: {
        _4 = _1
        _0 = _4
        goto bb3
    }
    bb5: {
        _5 = _1
        _0 = _5
        goto bb3
    }
}
"#,
    );
}

#[test]
fn a_match_that_is_a_statement_joins_the_arms_that_go_on() {
    assert_mir(
        r#"f(a int) {
    mut x := 0
    match a {
        1 => { x = 1 },
        _ => return,
    }
    x = 2
}"#,
        r#"f => {
    _0 none
    _1 int                                  // a
    mut _2 int                              // x
    bb0: {
        _2 = 0int
        switch _1 { 1int => bb1, _ => bb2 }
    }
    bb1: {
        _2 = 1int
        goto bb3
    }
    bb2: {
        _0 = ()
        return
    }
    bb3: {
        _2 = 2int
        _0 = ()
        return
    }
}
"#,
    );
}

#[test]
fn a_match_through_a_reference_binds_a_reference() {
    assert_mir(
        r#"f(a &int) int => match a { 1 => 2, n => 3 }"#,
        r#"f => {
    _0 int
    _1 &int                                 // a
    _2 &int                                 // n
    bb0: {
        switch *_1 { 1int => bb1, _ => bb2 }
    }
    bb1: {
        _0 = 2int
        goto bb3
    }
    bb2: {
        _2 = &*_1
        _0 = 3int
        goto bb3
    }
    bb3: {
        return
    }
}
"#,
    );
}
