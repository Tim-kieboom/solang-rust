//! Declarations (GRAMMAR 4.1): `:=` with optional type, `mut` and `const`, and destructuring.

declarations() {
    var := true
    var2 int := 1
    mut var3 := 'f'
    mut var4 char := 'f'
    const var5 := 1
    const var6 u8 := 1
    _ := compute()
    _unused := compute()

    // patterns on the left
    (first, mut second) := (1, 2)
    {id, name: label} := {id: 1, name: "a"}
    Run{result, faults, ..} := run(source)
    Wrapper(inner) := wrapped
    [one, two, three] := &triple

    // typed declarations of every kind
    shared &mut int := &mut var2
    maybe ?int := Some(1)
    pair (int, str) := (1, "a")
    list [dyn]int := [1, 2, 3]
    fixed [_]int := [1, 2, 3]
    call Fn(int) int := Fn{it + 1}

    // the value of a block, an `if` or a `match`
    chosen := if var { 1 } else { 2 }
    unwrapped := maybe.Some{it}.else{ return }
    block := { a := 1; a + 1 }
}
