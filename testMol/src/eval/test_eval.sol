import crate.parser.parse                               // the test file's own import (imports are per file)

runAll(src &str) [dyn]f64 {
    program := parse(src).Err{panic}
    mut env := Env.make()
    env.run(&program).Err{panic}
}

runFault(src &str) EvalFault {
    program := parse(src).Err{panic}
    mut env := Env.make()
    env.run(&program).Ok{ panic("expected a fault") }       // `Err` remains: unwraps the fault
}

#[test]
arithmetic() { assertEq(runAll("1 + 2 * 3\n(1 + 2) * 3\n-2 ^ 2"), [dyn]f64.[7.0, 9.0, -4.0]) }

#[test]
variables() { assertEq(runAll("let r = 2\nr * r + 1"), [dyn]f64.[5.0]) }

#[test]
functions() { assertEq(runAll("max(sqrt(16), 3)"), [dyn]f64.[4.0]) }

#[test]
divisionByZero() { assert(runFault("1 / 0") is .DivByZero) }

#[test]
unknownVariable() { assert(runFault("x + 1") is .UnknownVar(name: n) && n == "x") }

#[test]
wrongArgCount() { assert(runFault("sqrt(1, 2)") is .WrongArgCount(expected: 1, found: 2, ..)) }
