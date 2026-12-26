//! Literals that build values (GRAMMAR 5.7): arrays, tuples, named tuples and struct literals.

arrayLiterals() {
    numbers := [1, 2, 3]
    nested := [[1, 2], [3]]
    empty []int := []
    trailing := [1, 2,]
    multiline := [
        1,
        2,
    ]
    sliced := &[1, 2, 3]
    expressions := [a + 1, f(b), c.d]
    length := [1, 2, 3].len()
}

tupleLiterals() {
    unit := ()
    grouped := (1)
    first := pair.0
}

namedTuples() {
    block := { a := 1; a }
    empty := {}
}

structLiterals() {
    point := Point(x: 1, y: 2)
    shorthand := Data(text:, value: 2, ..)
    defaults := Data(..)
    generic := Wrapper<int>(value: 1)
    got := Data(text:).value()
    nested := Line(from: Point(x: 1, y: 2), to: Point(x: 3, y: 4))
}
