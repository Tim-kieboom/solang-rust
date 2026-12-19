//! Test files (GRAMMAR 2.1, 5.11): a `test_` file is only built for tests; no `#![if(test)]` is needed.

#[test]
numbersLex() { assertEq(tokens("1 2").len(), 3) }

#[test]
#[shouldPanic]
panics() { panic("expected") }

#[test]
#[shouldPanic("message")]
panicsWithMessage() { panic("message") }

#[test]
#[ignore]
ignored() { }

#[test]
#[ignore("not ready yet")]
ignoredWithReason() { }

// helpers are plain functions
tokens(source &str) [dyn]Token => lex(source)
