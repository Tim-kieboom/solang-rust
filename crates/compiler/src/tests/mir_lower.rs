//! THIR to MIR, end to end: source in, the printed MIR out. Straight-line code: operators, assignments and
//! calls, with the checks of GRAMMAR 5.15.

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
        r#"branches(a bool) int => if a { 1 } else { 2 }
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
