//! The `is` operator (GRAMMAR 5.6): a pattern test as a boolean expression.

tests() {
    if token is .Ident(_) | .Keyword(_) { }
    if opt is Some(v) { v }
    ready := a is Some(_) && b is None
    if token is not .Ident(_) { return }
    if tok is .Ident(name) { name.copy }
    if token is .Symbol(.LParen) { }
    if value is 1 | 2 | 3 { }
    if value is 1..=9 { }
    if pair is (0, _) { }
    if &words is [cmd, ..args] { run(cmd, args) }
    if x is (Foo{a, ..}) { }
    if x is Foo.Variant(a, b: 0) { }
    both := a is .A && b is .B || c is .C
    negated := !(a is .A)
    guard := a is n @ 1..=9 && n > 2
}
