//! Operators (GRAMMAR 5): every binary and unary operator, ranges, and line continuation.

arithmetic() {
    sum := 1 + 2 * 3 - 4 / 2 % 3
    power := 2 ** 3 ** 2
    root := 2 </ 4 == 2
    mixed := a ** b </ c * d + e
}

logic() {
    ok := a < b && b <= c || !d
    compare := a == b
    different := a != b
    greater := a > b
    atLeast := a >= b
    grouped := (a || b) && c
}

bits() {
    bits := a & b | c ^ d << 1 >> 2
    shiftLeft := a << 1
    shiftRight := a >> 1
}

prefix() {
    negative := -(a + b)
    flipped := !flag
    reference := &data
    mutableReference := &mut data
    dereference := *reference
    stacked := - -a
    double := !!flag
    both := &*reference
    through := **pointer
}

ranges() {
    half := 1..
    exclusive := 1..3
    inclusive := 1..=3
    until := ..3
    through := ..=3
    everything := ..
    computed := (a + 1)..(b * 2)
    suffixed := 1u8..3u8
}

tests() {
    isSome := value is Some(_)
    isNot := value is not None
    both := a is Some(_) && b is None
    inRange := count is 1..=9
}

// operators that continue the previous line
continuation() {
    ready := a > 0
        && b > 0
        || c
    total := a +
        b *
        c
}
