// Test file of the `lexer` package: it sees every item of the package, also the ones without `pub`.

#[test]
lexesNumbersAndSymbols() {
    kinds [dyn]Token& := [for s in Lexer.make("1 + 2.5") => s.Err{panic}.token]      // `.Err{panic}`: unwrap or panic with the fault
    assertEq(kinds, [dyn]Token&.[.Num(1.0), .Symbol(.Plus), .Num(2.5)])
}

#[test]
keywordsAndNames() {
    kinds [dyn]Token& := [for s in Lexer.make("let x") => s.Err{panic}.token]
    assertEq(kinds, [dyn]Token&.[.Let, .Ident("x")])
}

#[test]
reportsUnknownCharacters() {
    assert(tokens("1 $ 2") is Err(.UnknownChar(at: 2, found: '$')))
}

#[test]
spansCoverTheToken() {
    item := Lexer.make("  42").next().None{ panic("no token") }     // `Some` remains: a `Res`
    first := item.Err{panic}                                          // a new chain needs a new statement (O137)
    assertEq((first.at.start, first.at.end), (2, 4))
}

#[test]
peekDoesNotConsume() {
    mut lexer := Lexer.make("x + 1")
    mut ahead := Lookahead.make(&mut lexer)
    assert(ahead.peek() is Ok(Some(.Ident("x"))))
    assert(ahead.peek() is Ok(Some(.Ident("x"))))                    // still there
    assert(ahead.next() is Ok(Some(s)) && s.token == .Ident("x"))
    assert(ahead.peek() is Ok(Some(.Symbol(.Plus))))
}

#[test]
namesOutliveTheLookahead() => assert(firstName("1 + width") is Ok(Some("width")))
