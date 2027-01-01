// Reads the lexer one token ahead, lazily, instead of collecting every token first.
//
// Two borrows with different lives: `'a` is the mutable borrow of the lexer, `'src` is the source text
// the tokens point into. One hidden lifetime cannot say this: `struct Lookahead&(lexer &mut Lexer&)` is
// `MutBorrowsView` (GRAMMAR 3.1 rule 5), because it would keep the lexer borrowed for its whole life.

pub(crate) struct Lookahead&['a, 'src](
    lexer &'a mut Lexer&'src,
    peeked ?Spanned&'src,                                        // `Spanned` is `AutoClone`
)::{                                                             // the trailing block sees `'a` and `'src` of the declaration
    pub(crate) make(lexer &'a mut Lexer&'src) This => This(lexer:, peeked: .None)

    // The next token without consuming it. It borrows `'src`, so it outlives this `&mut this` call.
    pub(crate) peek(&mut this) Res<?Token&'src, LexFault> {
        if this.peeked is None {
            next := this.lexer.next().None{ return Ok(.None) }?     // `Some` remains: the `Res` inside, then `?`
            this.peeked = .Some(next)
        }
        Ok(this.peeked->Some{ it.token })
    }

    pub(crate) next(&mut this) Res<?Spanned&'src, LexFault> {
        if this.peeked.take() is Some(s) { return Ok(.Some(s)) }
        Ok(.Some(this.lexer.next().None{ return Ok(.None) }?))
    }
}

// The first name in `src`, read lazily. The lexer and the lookahead are locals, gone when this returns;
// the name is not, because it borrows `'src` and not the `&'a mut` borrow of the lexer (elision rule 2).
pub(crate) firstName(src &str) Res<?&str, LexFault> {
    mut lexer := Lexer.make(src)
    mut ahead Lookahead& := Lookahead.make(&mut lexer)          // `Lookahead&`: both lifetimes elided
    for ahead.next()? is Some(s) {
        if s.token is .Ident(name) { return Ok(.Some(name)) }
    }
    Ok(.None)
}
