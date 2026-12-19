//! Literals that build values (GRAMMAR 5.7): arrays, tuples, named tuples and struct literals.

arrays() {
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

tuples() {
    unit := ()
    grouped := (1)
    pair := (1, 2)
    single := (1,)
    triple := (1, "a", true)
    nested := ((1, 2), (3, 4))
    first := pair.0
}

namedTuples() {
    named := {id: 1, name: "a"}
    trailing := {id: 1, name: "a",}
    nested := {point: {x: 1, y: 2}, tags: ["a"]}
    nonLiteral := if flag { {a: 1} } else { {a: 2} }
    block := { a := 1; a }
    empty := {}
}

structLiterals() {
    point := Point{x: 1, y: 2}
    shorthand := Data{text, value: 2, ..}
    defaults := Data{..}
    update := Data{text, ..other}
    onlyUpdate := Data{..other}
    generic := Wrapper<int>{value: 1}
    path := Std.Point{x: 1, y: 2}
    multiline := Data{
        text,
        value: 2,
        ..
    }
    got := Data{text}.value()
    nested := Line{from: Point{x: 1, y: 2}, to: Point{x: 3, y: 4}}
}
