// Test helpers share the package namespace with `parser.sol`, so they need their own names (O132).
// `assertEq` is generic, so the expected text is a `str` too (`.copy`), not a `&str` (O139).

renderFirst(src &str) str {
    program := parse(src).Err{panic}
    match &program[0] {
        .Print(e) => e.render(),
        .Let(name:, value:) => f"let {name} = {value}",
    }
}

#[test]
precedence() => assertEq(renderFirst("1 + 2 * 3"), "(1 + (2 * 3))".copy)

#[test]
powerIsRightAssociative() => assertEq(renderFirst("2 ^ 3 ^ 2"), "(2 ^ (3 ^ 2))".copy)

#[test]
letAndCalls() => assertEq(renderFirst("let y = max(1, -x)"), "let y = max(1, (-x))".copy)

#[test]
emptyArguments() => assertEq(renderFirst("pi()"), "pi()".copy)

#[test]
missingParen() => assert(parse("(1 + 2") is Err(.UnexpectedEnd))

#[test]
lexFaultsPassThrough() { assert(parse("1 # 2") is Err(.Lex(.UnknownChar(at: 2, found: '#')))) }
