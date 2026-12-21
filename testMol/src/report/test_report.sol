import crate.parser.parse

// The first faulty line of `src`. The fault and the report are locals, dropped when this returns, and
// the line still lives: it borrows `'src`, not `'f`. With one shared lifetime this does not borrow check.
lineOfFirstFault(src &str) ?&str {
    fault := parse(src).Ok{ return .None }                       // `Err` remains: unwraps the fault
    report Report& := Report.make(src, &fault)                   // `Report&`: both lifetimes elided
    .Some(report.line(fault.at()?))
}

#[test]
findsTheFaultyLine() => assertEq(lineOfFirstFault("let x = 1\nlet y = )\nx"), Some("let y = )"))

#[test]
noFaultNoLine() => assertEq(lineOfFirstFault("1 + 2"), None)

#[test]
pointsAtTheColumn() {
    src := "1 +\n2 $ 3"
    fault := parse(src).Ok{ panic("expected a fault") }
    text := f"{Report.make(src, &fault)}"
    assert(text.endsWith("\n | 2 $ 3\n |   ^"))
}
