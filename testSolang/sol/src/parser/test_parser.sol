// Test helpers share the package namespace with `parser.sol`, so they need their own names (O132).

renderFirst(src &str) str {
    program := parse(src).Err{panic}
    match &program[0] {
        .Print(e) => e.render(),
        .Let(name:, value:) => f"let {name} = {value}",
    }
}

#[test]
precedence() => assertEq(renderFirst("1 + 2 * 3"), "(1 + (2 * 3))")

#[test]
powerIsRightAssociative() => assertEq(renderFirst("2 ^ 3 ^ 2"), "(2 ^ (3 ^ 2))")

#[test]
letAndCalls() => assertEq(renderFirst("let y = max(1, -x)"), "let y = max(1, (-x))")

#[test]
emptyArguments() => assertEq(renderFirst("pi()"), "pi()")

#[test]
missingParen() => assert(parse("(1 + 2") is Err(.UnexpectedEnd))

#[test]
lexFaultsPassThrough() { assert(parse("1 # 2") is Err(.Lex(.UnknownChar(at: 2, found: '#')))) }
