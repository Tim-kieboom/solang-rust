//! Newlines and terminators (GRAMMAR 1.2): where a line may continue and where it ends.

// a newline continues after `,`, an opener and a binary operator
continued() {
    a := add(1,
             2)
    b := [1,
          2]
    total := a +
             b
    c := add(
        1,
        2,
    )
    d := [
        1,
        2,
    ]
}

// a line that starts with `.` or a binary-only operator continues the previous one
chained(object Object, a int, b int, c bool) {
    result := object
        .first()
        .second()
        .third()
    ready := a > 0
        && b > 0
        || c
    shifted := a
        << 2
    other := a
        == b
}

// `;` separates statements on one line
separated() {
    a := 1; b := 2; c := 3
    call(); other()
}

// `else` and `where` may start a line
elseOnNextLine(a bool) int {
    if a {
        return 1
    }
    else {
        return 2
    }
}
