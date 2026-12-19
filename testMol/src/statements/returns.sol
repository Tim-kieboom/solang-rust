//! Return, tail expressions and `;` (GRAMMAR 4.3, 1.2): a newline ends a statement.

tail(a int, b int) int { a + b }
explicit(a int, b int) int { return a + b }
noValue(a int) { print(a); }
earlyReturn(a int) int {
    if a > 0 { return a }
    return -a
}
returnNothing() { return }
twoStatements() { a := 1; b := 2 }
oneLineBlock() int { a := 1; b := 2; a + b }
trailingSemicolon() { call(); }
returnsVariant() ?int { return .None }
returnsTuple() (int, int) { return (1, 2) }
returnsNamed() (id int, name str) { return {id: 1, name: "a"} }
returnsNever() never { return panic("never") }
