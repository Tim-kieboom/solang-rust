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
    Wrapper(inner) := wrapped
    // typed declarations of every kind
    shared &mut int := &mut var2
    list [dyn]int := [1, 2, 3]
    fixed [_]int := [1, 2, 3]
    // the value of a block, an `if` or a `match`
    chosen := if var { 1 } else { 2 }
    block := { a := 1; a + 1 }
}
