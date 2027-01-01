// Zero-copy parsing of access-log lines.
//
// An upload can hold millions of lines, so this is sol: every `Line&` points into the uploaded text,
// and parsing allocates nothing per line. The gol code calls it with a slice (`parseLines(&text)`),
// which crosses the boundary for free (GOL.md 7).
//
//     2026-12-21T10:00:02Z GET /pricing 500 0 310ms
//     time                 method path  status bytes latency

pub(crate) enum Method as &str (                 // `as &str` is `as &'static str` (O134)
    Get = "GET",
    Post = "POST",
    Put = "PUT",
    Delete = "DELETE",
    Other = "?",
)::impl AutoClone{}

pub(crate) struct Line&(                         // a view type: `path` borrows the uploaded text
    pub method Method,
    pub path &str,
    pub status u16,
    pub bytes u64,
    pub latencyMs u32,
)::impl AutoClone{}

// Faults own their data: they travel back into gol, long after the text is gone.
pub(crate) enum LineFault(
    MissingField(line uint, field &'static str),
    BadNumber(line uint, field &'static str),
)::impl Display {
    fmt(&this, f &mut Formatter) => f.pad(&match this {
        .MissingField(line:, field:) => f"line {line}: missing {field}",
        .BadNumber(line:, field:) => f"line {line}: {field} is not a number",
    })
}

// Every line of `text`, or the first malformed one. Blank lines are skipped. Elision rule 2: the lines borrow `text`.
pub(crate) parseLines(text &str) Res<[dyn]Line&, LineFault> {
    
    mut out := [dyn]Line&.()
    for i, raw in text.split('\n') {
        
        if raw.trim().isEmpty() { continue }
        out.push(parseLine(i + 1, raw)?)
    }
    
    Ok(out)
}

parseLine(number uint, raw &str) Res<Line&, LineFault> {
    
    mut fields := raw.split(' ')
    
    field(&mut fields, number, "time")?   
                                    // the timestamp is not summarised
    method := Method.tryFrom(field(&mut fields, number, "method")?).None{.Other}
    
    path := field(&mut fields, number, "path")?
    
    status := u16.parse(field(&mut fields, number, "status")?)
        ->Err{ LineFault.BadNumber(line: number, field: "status") }?
    
    bytes := u64.parse(field(&mut fields, number, "bytes")?)
        ->Err{ LineFault.BadNumber(line: number, field: "bytes") }?
    
    latency := field(&mut fields, number, "latency")?
    latencyMs := u32.parse(latency.stripSuffix("ms").None{latency})
        ->Err{ LineFault.BadNumber(line: number, field: "latency") }?
    
    Ok(Line(method:, path:, status:, bytes:, latencyMs:))
}

// The next space-separated field, or a fault naming it. `'a` is introduced by its first use (O140):
// the field borrows the text the iterator walks, not the iterator.
field<I: Iterator<Item = &'a str>>(fields &mut I, line uint, name &'static str) Res<&'a str, LineFault> =>
    fields.next().okOr(LineFault.MissingField(line:, field: name))
