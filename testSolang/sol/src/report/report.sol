// Renders a parse fault with the line it points at:
//
//     error: unexpected `)` at byte 18
//      | let y = )
//      |         ^
//
// `Report` borrows two things with different lives: the source (`'src`) and the fault (`'f`). `line`
// returns `&'src str`. With one hidden lifetime (`struct Report&(source &str, fault &ParseFault&)`) both
// borrows would share it, and a line could not outlive the fault it was found for (see `test_report.sol`).

import crate.parser.ParseFault
import std.fmt.FmtRes

pub struct Report&['src, 'f](
    source &'src str,
    fault &'f ParseFault&'src,                                   // the fault's tokens borrow the source too
)::{                                                             // the head names the lifetimes for the block (3.1)
    pub make(source &'src str, fault &'f ParseFault&'src) This => This(source:, fault:)

    // The byte where the line holding `at` starts.
    lineStart(&this, at uint) uint => this.source[..at].rfind('\n')->Some{ it + 1 }.None{ 0 }     // `->V{}` ends a chain (O137)

    // The whole line holding `at`, without its newline. `'src`, not the lifetime of `&this`.
    pub line(&this, at uint) &'src str {
        start := this.lineStart(at)
        end := this.source[at..].find('\n')->Some{ at + it }.None{ this.source.len() }
        src := this.source
        &src[start..end]
    }

    impl Display fmt(&this, f &mut Formatter&) FmtRes {
        at := this.fault.at().None{ this.source.len() }          // `UnexpectedEnd` points past the last byte
        indent := " ".repeat(at - this.lineStart(at))
        f.pad(&f"error: {this.fault}\n | {this.line(at)}\n | {indent}^")
    }
}
