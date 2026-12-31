// calc: a tiny calculator language, written to exercise the sol grammar (see NOTES.md).

import (
    crate.{parser.parse, eval.Env, report.Report}
    std.env
)

// How many decimals to print: validated once, at the edge, then trusted (GRAMMAR 2.10).
pub type Precision := u8 limit 0..=10

const DEFAULT_PRECISION u8 := 4

const PROGRAM := "
let r = 2
let area = pi() * r ^ 2
area
max(area, sqrt(2))
"

pub main() Res<none, str> {
    digits := uint.(readPrecision()?)                       // out of a limited type: the base cast, then widen
    program := parse(PROGRAM)->Err{ f"{Report.make(PROGRAM, &it)}" }?      // the report borrows the fault only inside the block
    mut calc := Env.make()                                  // not `env`: that would hide the import `std.env` (ShadowedName)
    values := calc.run(&program)->Err{ f"error: {it}" }?
    for i, v in values {
        println(f"[{i}] {v:.{digits}}")
    }
    Ok
}

// `--precision N` from the command line, else the default. The only way into `Precision` is `tryFrom`.
readPrecision() Res<Precision, str> {
    args := env.args().toDynArray()                         // the arguments are ambient (GRAMMAR 11.1)
    mut raw := DEFAULT_PRECISION
    for i, arg in &args {
        if arg == "--precision" {
            text := args.get(i + 1).None{ return Err("--precision needs a number".copy) }
            raw = u8.parse(text)->Err{ f"bad precision: {it}" }?
        }
    }
    Precision.tryFrom(raw).okOr(f"precision {raw} is not in 0..=10")
}
