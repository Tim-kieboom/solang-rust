// A black-box test: it sees only the `pub` items of the crate, like any outside user.

import crate.{parser.parse, eval.Env}

#[test]
circleArea() {
    program := parse("let r = 1\npi() * r ^ 2").Err{panic}
    mut env := Env.make()
    values := env.run(&program).Err{panic}
    assert((values[0] - 3.14159).abs() < 0.0001)
}
