//! THIR to MIR, end to end: source in, the printed MIR out. Operators with the checks of GRAMMAR 5.15,
//! assignments, calls and control flow (GRAMMAR 5.4 to 5.6), with `match` on literals, structs, methods and
//! parameter defaults (GRAMMAR 5.7, 5.38).

use crate::CompileFault;
use crate::tests::typeck_items::compiled;
use builder::BuildFaultTag;

/// The MIR of `source`, printed.
fn printed(source: &str) -> String {
    let (compiler, krate) = compiled(source);
    let mir = compiler.crate_data(krate).expect("compiled").mir();
    mir::visualize::mir_to_code(mir, compiler.crates())
}

/// The MIR of `source` is `expected`, the storage markers aside: they have tests of their own.
fn assert_mir(source: &str, expected: &str) {
    let text: String = printed(source)
        .split_inclusive('\n')
        .filter(|line| !line.trim_start().starts_with("Storage"))
        .collect();
    assert_eq!(text, expected, "{source}\n{text}");
}

#[test]
fn an_addition_is_checked_for_overflow() {
    assert_mir(
        r#"add(a int, b int) int => a + b"#,
        r#"add() {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    _3 bool
    'bb0: {
        _3 = overflows(_1 + _2)
        assert(!_3, Overflow) -> bb1
    }
    'bb1: {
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
        r#"f() {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    _3 int                                  // c
    _4 bool
    _5 bool
    _6 bool
    'bb0: {
        _4 = overflows(_1 * _2)
        assert(!_4, Overflow) -> bb1
    }
    'bb1: {
        _3 = _1 * _2
        _5 = _2 == 0int
        assert(!_5, DivideByZero) -> bb2
    }
    'bb2: {
        _6 = overflows(_3 / _2)
        assert(!_6, Overflow) -> bb3
    }
    'bb3: {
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
        r#"f() {
    _0 uint
    _1 uint                                 // a
    _2 uint                                 // b
    _3 bool
    'bb0: {
        _3 = _2 == 0uint
        assert(!_3, DivideByZero) -> bb1
    }
    'bb1: {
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
        r#"f() {
    _0 bool
    _1 f64                                  // a
    _2 f64                                  // b
    _3 f64
    'bb0: {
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
        r#"f() {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    _3 int                                  // c
    _4 bool
    _5 int                                  // d
    _6 bool                                 // e
    _7 bool
    'bb0: {
        _4 = overflows(-_1)
        assert(!_4, Overflow) -> bb1
    }
    'bb1: {
        _3 = -_1
        _5 = -5int
        _6 = !true
        _7 = overflows(_3 << _2)
        assert(!_7, ShiftOverflow) -> bb2
    }
    'bb2: {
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
        r#"f() {
    _0 none
    _1 int                                  // a
    mut _2 int                              // x
    _3 bool
    'bb0: {
        _2 = _1
        _2 = 2int
        _3 = overflows(_2 + _1)
        assert(!_3, Overflow) -> bb1
    }
    'bb1: {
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
        r#"keep() {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    'bb0: {
        _0 = _1
        return
    }
}
f() {
    _0 int
    _1 int                                  // x
    _2 int
    'bb0: {
        _2 = keep(_1, 1int) -> bb1
    }
    'bb1: {
        _0 = keep(_2, _1) -> bb2
    }
    'bb2: {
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
        r#"f() {
    _0 int
    _1 int                                  // a
    mut _2 int                              // x
    _3 int
    _4 int
    _5 bool
    'bb0: {
        _2 = _1
        _3 = _2
        _2 = 2int
        _4 = _2
        _5 = overflows(_3 + _4)
        assert(!_5, Overflow) -> bb1
    }
    'bb1: {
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
        r#"struct Held(id int)
enum Pick (A(Held), B(Held))
branches(p Pick) int => match p { .A(h) | .B(h) if true => 1, _ => 2 }
one() int => 1
unknown() int => nope()"#,
        r#"one() {
    _0 int
    'bb0: {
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
        r#"f() {
    _0 int
    _1 bool                                 // c
    'bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    'bb1: {
        _0 = 1int
        goto bb3
    }
    'bb2: {
        _0 = 2int
        goto bb3
    }
    'bb3: {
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
        r#"f() {
    _0 none
    _1 bool                                 // c
    mut _2 int                              // x
    'bb0: {
        _2 = 0int
        switch _1 { false => bb2, _ => bb1 }
    }
    'bb1: {
        _2 = 1int
        goto bb2
    }
    'bb2: {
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
        r#"f() {
    _0 int
    _1 bool                                 // c
    'bb0: {
        goto bb1
    }
    'bb1: {
        switch _1 { false => bb3, _ => bb2 }
    }
    'bb2: {
        goto bb1
    }
    'bb3: {
        _0 = 3int
        goto bb4
    }
    'bb4: {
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
        r#"f() {
    _0 int
    mut _1 int                              // i
    _2 bool
    _3 bool
    'bb0: {
        _1 = 0int
        goto bb1
    }
    'bb1: {
        _2 = _1 < 10int
        switch _2 { false => bb3, _ => bb2 }
    }
    'bb2: {
        _3 = overflows(_1 + 1int)
        assert(!_3, Overflow) -> bb4
    }
    'bb3: {
        goto bb6
    }
    'bb4: {
        _1 = _1 + 1int
        goto bb5
    }
    'bb5: {
        goto bb1
    }
    'bb6: {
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
        r#"f() {
    _0 int
    _1 bool                                 // c
    'bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    'bb1: {
        _0 = 1int
        return
    }
    'bb2: {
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
        r#"f() {
    _0 int
    _1 bool                                 // c
    'bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    'bb1: {
        _0 = 1int
        return
    }
    'bb2: {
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
        r#"f() {
    _0 int
    'bb0: {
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
        r#"f() {
    _0 bool
    _1 bool                                 // a
    _2 bool                                 // b
    'bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    'bb1: {
        _0 = _2
        goto bb3
    }
    'bb2: {
        _0 = false
        goto bb3
    }
    'bb3: {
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
        r#"f() {
    _0 bool
    _1 bool                                 // a
    _2 bool                                 // b
    'bb0: {
        switch _1 { false => bb1, _ => bb2 }
    }
    'bb1: {
        _0 = _2
        goto bb3
    }
    'bb2: {
        _0 = true
        goto bb3
    }
    'bb3: {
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
        r#"die() {
    _0 never
    'bb0: {
        _0 = die()
    }
}
f() {
    _0 int
    _1 bool                                 // c
    'bb0: {
        switch _1 { false => bb2, _ => bb1 }
    }
    'bb1: {
        _0 = die()
    }
    'bb2: {
        _0 = 1int
        goto bb3
    }
    'bb3: {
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
        r#"f() {
    _0 int
    _1 int                                  // a
    'bb0: {
        switch _1 { 0int => bb1, _ => bb2 }
    }
    'bb1: {
        _0 = 1int
        goto bb3
    }
    'bb2: {
        _0 = 2int
        goto bb3
    }
    'bb3: {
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
        r#"f() {
    _0 int
    _1 int                                  // a
    'bb0: {
        switch _1 { 1int => bb1, 2int => bb1, _ => bb2 }
    }
    'bb1: {
        _0 = 1int
        goto bb3
    }
    'bb2: {
        _0 = 2int
        goto bb3
    }
    'bb3: {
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
        r#"f() {
    _0 int
    _1 bool                                 // a
    'bb0: {
        switch _1 { true => bb1, _ => bb2 }
    }
    'bb1: {
        _0 = 1int
        goto bb3
    }
    'bb2: {
        switch _1 { false => bb4, _ => bb5 }
    }
    'bb3: {
        return
    }
    'bb4: {
        _0 = 2int
        goto bb3
    }
    'bb5: {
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
        r#"f() {
    _0 int
    _1 int                                  // a
    _2 bool
    _3 bool
    _4 bool
    _5 bool
    'bb0: {
        _2 = _1 >= 1int
        switch _2 { false => bb2, _ => bb1 }
    }
    'bb1: {
        _3 = _1 <= 9int
        switch _3 { false => bb2, _ => bb3 }
    }
    'bb2: {
        _4 = _1 >= 10int
        switch _4 { false => bb6, _ => bb5 }
    }
    'bb3: {
        _0 = 1int
        goto bb4
    }
    'bb4: {
        return
    }
    'bb5: {
        _5 = _1 < 20int
        switch _5 { false => bb6, _ => bb7 }
    }
    'bb6: {
        _0 = 3int
        goto bb4
    }
    'bb7: {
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
        r#"f() {
    _0 int
    _1 int                                  // a
    _2 int                                  // n
    _3 bool
    _4 int                                  // m
    _5 int                                  // other
    'bb0: {
        _2 = _1
        _3 = _2 > 0int
        switch _3 { false => bb2, _ => bb1 }
    }
    'bb1: {
        _0 = _2
        goto bb3
    }
    'bb2: {
        switch _1 { 0int => bb4, _ => bb5 }
    }
    'bb3: {
        return
    }
    'bb4: {
        _4 = _1
        _0 = _4
        goto bb3
    }
    'bb5: {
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
        r#"f() {
    _0 none
    _1 int                                  // a
    mut _2 int                              // x
    'bb0: {
        _2 = 0int
        switch _1 { 1int => bb1, _ => bb2 }
    }
    'bb1: {
        _2 = 1int
        goto bb3
    }
    'bb2: {
        _0 = ()
        return
    }
    'bb3: {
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
        r#"f() {
    _0 int
    _1 &int                                 // a
    _2 &int                                 // n
    'bb0: {
        switch *_1 { 1int => bb1, _ => bb2 }
    }
    'bb1: {
        _0 = 2int
        goto bb3
    }
    'bb2: {
        _2 = &*_1
        _0 = 3int
        goto bb3
    }
    'bb3: {
        return
    }
}
"#,
    );
}

#[test]
fn a_struct_literal_takes_its_fields_in_declaration_order() {
    assert_mir(
        r#"struct Point(x int, y int)
f(a int) Point => Point(y: a, x: 1)"#,
        r#"f() {
    _0 Point
    _1 int                                  // a
    'bb0: {
        _0 = Point(1int, _1)
        return
    }
}
"#,
    );
}

#[test]
fn constant_defaults_fill_the_fields_that_are_left_out() {
    assert_mir(
        r#"struct Point(x int = 3, y int = -1, z int)
f() Point => Point(z: 2, ..)"#,
        r#"f() {
    _0 Point
    'bb0: {
        _0 = Point(3int, -1int, 2int)
        return
    }
}
"#,
    );
}

#[test]
fn an_update_copies_the_fields_it_does_not_list() {
    assert_mir(
        r#"struct Point(x int, y int)
f(p Point) Point => Point(x: 5, ..p)"#,
        r#"f() {
    _0 Point
    _1 Point                                // p
    'bb0: {
        _0 = Point(5int, _1.y)
        return
    }
}
"#,
    );
}

#[test]
fn a_field_is_a_place() {
    assert_mir(
        r#"struct Point(x int, y int)
f(mut p Point) int {
    p.x = p.y
    p.x += 1
    p.x
}"#,
        r#"f() {
    _0 int
    mut _1 Point                            // p
    _2 bool
    'bb0: {
        _1.x = _1.y
        _2 = overflows(_1.x + 1int)
        assert(!_2, Overflow) -> bb1
    }
    'bb1: {
        _1.x = _1.x + 1int
        _0 = _1.x
        return
    }
}
"#,
    );
}

#[test]
fn a_field_is_read_through_a_reference() {
    assert_mir(
        r#"struct Point(x int, y int)
f(p &Point) int => p.x"#,
        r#"f() {
    _0 int
    _1 &Point                               // p
    'bb0: {
        _0 = (*_1).x
        return
    }
}
"#,
    );
}

#[test]
fn a_method_takes_its_receiver_first() {
    assert_mir(
        r#"struct Counter(count int)
Counter::get(&this) int => this.count
Counter::bump(&mut this, by int = 1) { this.count += by }
f() int {
    mut c := Counter(count: 0)
    c.bump()
    c.get()
}"#,
        r#"f() {
    _0 int
    mut _1 Counter                          // c
    _2 none
    _3 &mut Counter
    _4 &Counter
    'bb0: {
        _1 = Counter(0int)
        _3 = &mut _1
        _2 = bump(_3, 1int) -> bb1
    }
    'bb1: {
        _4 = &_1
        _0 = get(_4) -> bb2
    }
    'bb2: {
        return
    }
}
get() {
    _0 int
    _1 &Counter                             // this
    'bb0: {
        _0 = (*_1).count
        return
    }
}
bump() {
    _0 none
    _1 &mut Counter                         // this
    _2 int                                  // by
    _3 bool
    'bb0: {
        _3 = overflows((*_1).count + _2)
        assert(!_3, Overflow) -> bb1
    }
    'bb1: {
        (*_1).count = (*_1).count + _2
        _0 = ()
        return
    }
}
"#,
    );
}

#[test]
fn a_field_is_read_before_a_method_that_writes_it() {
    assert_mir(
        r#"struct Counter(count int)
Counter::take(&mut this) int => this.count
f(mut c Counter) int => c.count + c.take()"#,
        r#"f() {
    _0 int
    mut _1 Counter                          // c
    _2 int
    _3 int
    _4 &mut Counter
    _5 bool
    'bb0: {
        _2 = _1.count
        _4 = &mut _1
        _3 = take(_4) -> bb1
    }
    'bb1: {
        _5 = overflows(_2 + _3)
        assert(!_5, Overflow) -> bb2
    }
    'bb2: {
        _0 = _2 + _3
        return
    }
}
take() {
    _0 int
    _1 &mut Counter                         // this
    'bb0: {
        _0 = (*_1).count
        return
    }
}
"#,
    );
}

#[test]
fn omitted_defaults_are_evaluated_after_the_written_arguments_in_declaration_order() {
    assert_mir(
        r#"one() int => 1
two() int => 2
three() int => 3
keep(a int = one(), b int = 0, c int = two()) int => b
f() int => keep(b: three())"#,
        r#"one() {
    _0 int
    'bb0: {
        _0 = 1int
        return
    }
}
two() {
    _0 int
    'bb0: {
        _0 = 2int
        return
    }
}
three() {
    _0 int
    'bb0: {
        _0 = 3int
        return
    }
}
keep() {
    _0 int
    _1 int                                  // a
    _2 int                                  // b
    _3 int                                  // c
    'bb0: {
        _0 = _2
        return
    }
}
f() {
    _0 int
    _1 int
    _2 int
    _3 int
    'bb0: {
        _1 = three() -> bb1
    }
    'bb1: {
        _2 = one() -> bb2
    }
    'bb2: {
        _3 = two() -> bb3
    }
    'bb3: {
        _0 = keep(_2, _1, _3) -> bb4
    }
    'bb4: {
        return
    }
}
"#,
    );
}

#[test]
fn a_field_default_is_evaluated_after_the_listed_fields() {
    assert_mir(
        r#"struct P(x int = one(), y int)
one() int => 1
two() int => 2
f() P => P(y: two(), ..)"#,
        r#"one() {
    _0 int
    'bb0: {
        _0 = 1int
        return
    }
}
two() {
    _0 int
    'bb0: {
        _0 = 2int
        return
    }
}
f() {
    _0 P
    _1 int
    _2 int
    'bb0: {
        _1 = two() -> bb1
    }
    'bb1: {
        _2 = one() -> bb2
    }
    'bb2: {
        _0 = P(_2, _1)
        return
    }
}
"#,
    );
}

/// Its value never ends, so there is nothing to write out at the call.
#[test]
fn a_default_that_needs_itself_is_left_out() {
    assert_mir(
        r#"again(a int = again()) int => a
f() int => again()"#,
        r#"again() {
    _0 int
    _1 int                                  // a
    'bb0: {
        _0 = _1
        return
    }
}
"#,
    );
}

#[test]
fn an_assignment_writes_its_place_once_and_after_the_whole_value() {
    // a call or a branch writes a temporary: its own arguments and conditions may still read the place
    assert_mir(
        r#"same(r &int) int => *r
f(mut x int, c bool) {
    x = same(&x)
    x = if c { x } else { 0 }
}"#,
        r#"same() {
    _0 int
    _1 &int                                 // r
    'bb0: {
        _0 = *_1
        return
    }
}
f() {
    _0 none
    mut _1 int                              // x
    _2 bool                                 // c
    _3 int
    _4 &int
    _5 int
    'bb0: {
        _4 = &_1
        _3 = same(_4) -> bb1
    }
    'bb1: {
        _1 = _3
        switch _2 { false => bb3, _ => bb2 }
    }
    'bb2: {
        _5 = _1
        goto bb4
    }
    'bb3: {
        _5 = 0int
        goto bb4
    }
    'bb4: {
        _1 = _5
        _0 = ()
        return
    }
}
"#,
    );
}

/// The builder faults of `source`, and how many faults it has in all.
fn build_faults(source: &str) -> (Vec<BuildFaultTag>, usize) {
    let (compiler, _) = compiled(source);
    let tags = compiler
        .faults()
        .iter()
        .filter_map(|fault| match fault {
            CompileFault::Build(fault) => Some(fault.kind.tag()),
            _ => None,
        })
        .collect();
    (tags, compiler.faults().len())
}

#[test]
fn a_body_that_cannot_be_lowered_is_a_fault() {
    let source = "struct Held(id int)\nenum Pick (A(Held), B(Held))\n\
                  f(p Pick) int => match p {\n    .A(h) | .B(h) if true => 1,\n    _ => 2,\n}";
    assert_eq!(
        build_faults(source),
        (vec![BuildFaultTag::NotYetSupported], 1)
    );
}

#[test]
fn a_body_with_a_fault_of_an_earlier_stage_is_no_second_fault() {
    assert_eq!(build_faults("f() { x u8 := 300 }"), (vec![], 1));
    assert_eq!(build_faults("f() { x := unknown }"), (vec![], 1));
}

#[test]
fn a_local_and_a_temporary_live_from_where_they_are_needed_to_their_end() {
    let source = "f(n int) int {\n    x := n + 1\n    x\n}";
    assert_eq!(
        printed(source),
        r#"f() {
    _0 int
    _1 int                                  // n
    _2 int                                  // x
    _3 bool
    'bb0: {
        StorageLive(_2)
        StorageLive(_3)
        _3 = overflows(_1 + 1int)
        assert(!_3, Overflow) -> bb1
    }
    'bb1: {
        _2 = _1 + 1int
        StorageDead(_3)
        _0 = _2
        StorageDead(_2)
        return
    }
}
"#
    );
}

#[test]
fn a_local_of_a_loop_is_new_on_every_round() {
    let text = printed(
        "f(n int) {\n    mut i := 0\n    for {\n        x := i\n        if x == n { break }\n        i = x\n    }\n}",
    );
    assert!(text.contains("StorageLive(_3)\n        _3 = _2"), "{text}");
    // on the way out and on the way round
    assert_eq!(text.matches("StorageDead(_3)").count(), 2, "{text}");
}

#[test]
fn a_return_ends_every_local_the_last_declared_first() {
    let text =
        printed("f(n int) int {\n    a := n\n    b := a\n    if b == 0 { return a }\n    b\n}");
    let leaving = "_0 = _2\n        StorageDead(_4)\n        StorageDead(_3)\n        StorageDead(_2)\n        return";
    assert!(text.contains(leaving), "{text}");
}

#[test]
fn a_name_bound_by_an_arm_ends_also_when_its_guard_fails() {
    let text = printed("f(n int) int => match n {\n    x if x > 0 => x,\n    _ => 0,\n}");
    assert_eq!(text.matches("StorageLive(_2)").count(), 1, "{text}");
    assert_eq!(text.matches("StorageDead(_2)").count(), 2, "{text}");
}

#[test]
fn every_local_has_the_span_of_its_declaration() {
    let (compiler, krate) = compiled("f(n int) int {\n    x := n\n    x + 1\n}");
    let mir = compiler.crate_data(krate).expect("compiled").mir();
    let (_, body) = mir.bodies().next().expect("`f`");
    let lines: Vec<_> = body
        .locals()
        .map(|(_, local)| local.span.start.line)
        .collect();
    // the return value, `n`, `x` and the overflow flag
    assert_eq!(lines, [1, 1, 2, 3]);
}

#[test]
fn generic_code_is_built_once_over_its_parameters() {
    assert_eq!(build_faults("same<T>(x T) T => x"), (vec![], 0));
    assert_eq!(
        build_faults("same<T>(x T) T => x\nf() u8 => same(1)"),
        (vec![], 0)
    );
    let text = printed("same<T>(x T) T => x\nf() u8 => same(1)");
    assert!(text.contains("same<u8>("), "{text}");
}

#[test]
fn each_thing_that_cannot_be_lowered_is_a_fault() {
    for source in [
        // a default that needs itself would be written out without end
        "g(n int = g()) int => n\nf() int => g()",
        // a `return` in a default would leave the function that omits it
        "g(n int = { return 1 }) int => n\nf() int => g()",
    ] {
        let (tags, faults) = build_faults(source);
        assert!(
            !tags.is_empty() && tags.len() == faults,
            "{tags:?} of {faults}\n{source}"
        );
    }
}
