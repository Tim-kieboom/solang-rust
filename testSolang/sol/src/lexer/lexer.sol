// The lexer: a view over the source text.
//
// `struct Lexer&` has one hidden lifetime. Inside its blocks that lifetime is `'This`: a token's text
// lives as long as the source, longer than the `&mut this` borrow that produced it.

pub(crate) struct Lexer&(
    src &str, 
    pos uint,
)::{
    pub(crate) make(src &str) This& => This(src:, pos: 0)          // elision rule 2: the lexer borrows from `src`

    impl Iterator {
        type Item := Res<Spanned&'This, LexFault>

        next(&mut this) ?This.Item {
            this.skipSpaces()
            if this.pos == this.src.len() { return .None }
            Some(this.lexOne())                                     // not `.Some`: a line starting with `.` continues the line before (1.2)
        }
    }

    lexOne(&mut this) Res<Spanned&'This, LexFault> {
        start := this.pos
        c := this.bump()
        token Token& := match c {
            '\n' => .Newline,
            '0'..='9' => .Num(this.number(start)?),
            c if c.isAlpha() || c == '_' => this.word(start),       // the arm binding hides the outer `c` (O136)
            _ => .Symbol(this.symbol(start, c)?),
        }
        Ok(Spanned(token:, at: Span(start:, end: this.pos)))
    }

    // The text from `start` to the current position. `'This`, not the lifetime of `&this`:
    // the slice points into the source, so it outlives this call.
    text(&this, start uint) &'This str {
        src := this.src
        &src[start..this.pos]
    }

    peekChar(&this) ?char => this.src[this.pos..].chars().next()

    bump(&mut this) char {
        c := this.peekChar().None{ unreachable() }                   // only called when a char is left
        this.pos += c.lenUtf8()
        c
    }

    skipSpaces(&mut this) {
        for this.peekChar() is Some(' ' | '\t' | '\r') { this.bump() }
    }

    number(&mut this, start uint) Res<f64, LexFault> {
        for this.peekChar() is Some(d) && (d.isDigit() || d == '.') { this.bump() }
        f64.parse(this.text(start))->Err{ LexFault.BadNumber(at: start) }      // map the error, keep the value
    }

    word(&mut this, start uint) Token&'This {                        // `Token&` alone would borrow from `&mut this`
        for this.peekChar() is Some(c) && (c.isAlpha() || c.isDigit() || c == '_') { this.bump() }
        name := this.text(start)
        if name == "let" { .Let } else { .Ident(name) }
    }

    symbol(&this, start uint, c char) Res<Symbol, LexFault> =>
        Symbol.tryFrom(this.text(start)).okOr(LexFault.UnknownChar(at: start, found: c))
}

// Every token of `src`, or the first fault. Used by the parser package, so `pub(crate)`.
pub(crate) tokens(src &str) Res<[dyn]Spanned&, LexFault> {
    mut out := [dyn]Spanned&.()                                      // a cast target is a type: it keeps the `&` (O138)
    for item in Lexer.make(src) { out.push(item?) }
    Ok(out)
}
