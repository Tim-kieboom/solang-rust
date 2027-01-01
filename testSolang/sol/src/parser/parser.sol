// A Pratt parser over the token list.
//
// `Parser&` holds the tokens by value. It does not hold a `&mut Lexer&`: behind a `&mut` the view's own
// lifetime may not appear again (`MutBorrowsView`, GRAMMAR 3.1), so owning is the simple design.

import (
    crate.lexer.{tokens, Token, Symbol, Spanned, Span, LexFault}
    std.fmt.FmtRes
)
pub enum ParseFault&(
    Lex(#[from] LexFault),                               // `?` on a `Res<_, LexFault>` converts through this
    Unexpected(found Token&, at Span),
    UnexpectedEnd,
)::{
    impl Display fmt(&this, f &mut Formatter&) FmtRes => f.pad(&match this {
        .Lex(fault) => f"{fault}",
        .Unexpected(found:, at:) => f"unexpected {found:?} at byte {at.start}",
        .UnexpectedEnd => "unexpected end of input".copy,
    })

    // The byte the fault points at; `None` for `UnexpectedEnd`.
    pub(crate) at(&this) ?uint => match this {
        .Lex(.UnknownChar(at:, ..)) | .Lex(.BadNumber(at:)) => .Some(*at),
        .Unexpected(at:, ..) => .Some(at.start),
        .UnexpectedEnd => .None,
    }
}

struct Parser&(
    tokens [dyn]Spanned&, 
    pos uint,
)::{
    make(list [dyn]Spanned&'This) This => This(tokens: list, pos: 0)   // not `tokens`: that would hide the import (ShadowedName)

    peek(&this) ?Token&'This => this.tokens.get(this.pos)->Some{ it.token }   // map the `?&Spanned` to its token

    advance(&mut this) ?Spanned&'This {
        next := this.tokens.get(this.pos)->Some{ *it }      // `Spanned` is `AutoClone`
        if next is Some(_) { this.pos += 1 }
        next
    }

    expect(&mut this, want Symbol) Res<none, ParseFault&'This> {
        next := this.advance().None{ return Err(.UnexpectedEnd) }      // `Some` remains: unwraps
        if next.token != .Symbol(want) {                              // `want` in a pattern would bind, so compare
            return Err(.Unexpected(found: next.token, at: next.at))
        }
        Ok
    }

    statement(&mut this) Res<Stmt&'This, ParseFault&'This> {
        if this.peek() is Some(.Let) {
            this.advance()
            name := this.ident()?
            this.expect(.Assign)?
            return Ok(.Let(name:, value: this.expr(0)?))
        }
        Ok(.Print(this.expr(0)?))
    }

    ident(&mut this) Res<&'This str, ParseFault&'This> {
        next := this.advance().None{ return Err(.UnexpectedEnd) }
        match next.token {
            .Ident(name) => Ok(name),
            other => Err(.Unexpected(found: other, at: next.at)),
        }
    }

    // Precedence climbing: parse a prefix, then fold in operators that bind at least `minPower`.
    expr(&mut this, minPower u8) Res<Expr&'This, ParseFault&'This> {
        mut left := this.prefix()?
        for {
            sym := match this.peek() {
                Some(.Symbol(s)) => s,
                _ => break,                                           // a newline, a name, the end
            }
            op := BinOp.fromSymbol(sym).None{ break }                 // `)` or `,`: not an operator
            (leftPower, rightPower) := op.power()
            if leftPower < minPower { break }
            this.advance()
            right := this.expr(rightPower)?
            left = .Binary(op:, left: new(left), right: new(right))
        }
        Ok(left)
    }

    prefix(&mut this) Res<Expr&'This, ParseFault&'This> {
        next := this.advance().None{ return Err(.UnexpectedEnd) }
        match next.token {
            .Num(n) => Ok(.Num(n)),
            .Ident(name) => {
                if this.peek() is not Some(.Symbol(.LParen)) { return Ok(.Var(name)) }
                this.advance()
                Ok(.Call(name:, args: this.args()?))
            },
            .Symbol(.Minus) => Ok(.Neg(new(this.expr(5)?))),
            .Symbol(.LParen) => {
                inner := this.expr(0)?
                this.expect(.RParen)?
                Ok(inner)
            },
            token => Err(.Unexpected(found: token, at: next.at)),
        }
    }

    // The arguments after `name(`, up to and including the `)`.
    args(&mut this) Res<[dyn]Expr&'This, ParseFault&'This> {
        mut args := [dyn]Expr&.()
        if this.peek() == Some(.Symbol(.RParen)) {
            this.advance()
            return Ok(args)
        }
        for {
            args.push(this.expr(0)?)
            match this.advance() {
                Some(s) if s.token == .Symbol(.Comma) => {},
                Some(s) if s.token == .Symbol(.RParen) => break,
                Some(s) => return Err(.Unexpected(found: s.token, at: s.at)),
                None => return Err(.UnexpectedEnd),
            }
        }
        Ok(args)
    }
}

// Parse a whole program: one statement per line. Elision rule 2: the tree borrows from `src`.
pub parse(src &str) Res<[dyn]Stmt&, ParseFault&> {
    mut parser := Parser.make(tokens(src)?)
    mut program := [dyn]Stmt&.()
    for parser.peek() is Some(token) {
        if token == .Newline {
            parser.advance()
            continue
        }
        program.push(parser.statement()?)
    }
    Ok(program)
}
