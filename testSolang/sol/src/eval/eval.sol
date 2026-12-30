// The evaluator: walks the tree, keeps variables in an environment.

import (
    crate.parser.{Expr, Stmt}
    std.fmt.FmtRes
)

pub enum EvalFault(
    UnknownVar(name str),                                // owned names: a fault outlives the source text
    UnknownFunction(name str),
    WrongArgCount(name str, expected uint, found uint),
    DivByZero,
)::impl Display {
    fmt(&this, f &mut Formatter&) FmtRes => f.pad(&match this {
        .UnknownVar(name:) => f"unknown variable `{name}`",
        .UnknownFunction(name:) => f"unknown function `{name}`",
        .WrongArgCount(name:, expected:, found:) => f"`{name}` takes {expected} argument(s), got {found}",
        .DivByZero => "division by zero".copy,
    })
}

pub struct Env(                                         // fields are package-level: only `eval` touches them
    vars Map<str, f64>,
)::{                     
    pub make() This => This(vars: Map.())

    // Runs every statement and returns the values of the expression statements, in order.
    pub run(&mut this, program [&]Stmt&) Res<[dyn]f64, EvalFault> {
        mut shown := [dyn]f64.()
        for stmt in program {
            match stmt {
                .Let(name:, value:) => {
                    v := this.eval(value)?
                    this.vars.insert(name.copy, v);              // `;` drops the old value; `.copy` on a `&str` makes an owned `str`
                },
                .Print(e) => shown.push(this.eval(e)?),
            }
        }
        Ok(shown)
    }

    eval(&this, e &Expr&) Res<f64, EvalFault> => match e {
        .Num(n) => Ok(*n),
        .Var(name) => {
            v := this.vars.get(name).None{ return Err(.UnknownVar(name: f"{name}")) }
            Ok(*v)
        },
        .Neg(inner) => Ok(-this.eval(inner)?),                  // `inner &*Expr&` reborrows to `&Expr&` (O139)
        .Binary(op:, left:, right:) => {
            l := this.eval(left)?
            r := this.eval(right)?
            match op {
                .Add => Ok(l + r),
                .Sub => Ok(l - r),
                .Mul => Ok(l * r),
                .Div => if r == 0.0 { Err(.DivByZero) } else { Ok(l / r) },
                .Pow => Ok(l ** r),
            }
        },
        .Call(name:, args:) => this.call(name, args),         // `&&str` to `&str`, `&[dyn]Expr&` to `[&]Expr&`
    }

    call(&this, name &str, args [&]Expr&) Res<f64, EvalFault> {
        // Only `call` needs this check, so it is a nested function. Its parameters hide the
        // outer `name` and `args` inside it (O136).
        arity(name &str, args [&]Expr&, want uint) Res<none, EvalFault> {
            if args.len() != want {
                return Err(.WrongArgCount(name: f"{name}", expected: want, found: args.len()))
            }
            Ok
        }

        mut values := [dyn]f64.()
        for arg in args { values.push(this.eval(arg)?) }
        match name {
            "sqrt" => { arity(name, args, 1)?; Ok(values[0].sqrt()) },
            "max" => { arity(name, args, 2)?; Ok(values[0].max(values[1])) },
            "pi" => { arity(name, args, 0)?; Ok(f64.PI) },
            _ => Err(.UnknownFunction(name: f"{name}")),
        }
    }
}
