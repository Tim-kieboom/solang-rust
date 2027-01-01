// The syntax tree. Names borrow from the source, so the nodes are view types; children live on the
// heap behind the owned pointer `*T`.

import (
    crate.lexer.Symbol                               // imports are per file: `parser.sol` has its own
    std.fmt.FmtRes
)

pub enum Expr&(
    Num(f64),
    Var(&str),
    Neg(*Expr&),
    Binary(op BinOp, left *Expr&, right *Expr&),        // struct-like payload: built and matched by name
    Call(name &str, args [dyn]Expr&),
)

pub enum Stmt&(
    Let(name &str, value Expr&),
    Print(Expr&),
)

pub enum BinOp as &str (
    Add = "+", 
    Sub = "-", 
    Mul = "*", 
    Div = "/", 
    Pow = "^",
)::{
    impl AutoClone{}
    
    // Binding power (left, right) for the Pratt loop; `^` binds to the right.
    pub power(this) (u8, u8) => match this {
        .Add | .Sub => (1, 2),
        .Mul | .Div => (3, 4),
        .Pow => (6, 5),
    }

    // `+` is both a `Symbol` and a `BinOp` value, so one cast through the text connects them.
    pub fromSymbol(s Symbol) ?BinOp => BinOp.tryFrom(<&str>.(s))
}

Expr::{
    // Fully parenthesised, for tests and error messages.
    pub render(&this) str => match this {
        .Num(n) => f"{n}",
        .Var(name) => f"{name}",
        .Neg(inner) => f"(-{inner.render()})",
        .Binary(op:, left:, right:) => f"({left.render()} {op} {right.render()})",
        .Call(name:, args:) => {
            list := args.iter().map(Fn{ it.render() }).join(", ")
            f"{name}({list})"
        },
    }

    impl Display fmt(&this, f &mut Formatter&) FmtRes => f.pad(&this.render())
}
