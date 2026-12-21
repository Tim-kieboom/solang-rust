const SAMPLE := "
2026-12-21T10:00:00Z GET /pricing 200 5120 12ms
2026-12-21T10:00:01Z POST /signup 201 230 48ms
2026-12-21T10:00:02Z GET /pricing 500 0 310ms
"

#[test]
parsesFields() {
    lines := parseLines(SAMPLE).Err{panic}
    assertEq(lines.len(), 3)
    first := lines[0]
    assertEq((first.method, first.path, first.status, first.latencyMs), (Method.Get, "/pricing", 200, 12))
}

#[test]
unknownMethodsAreKept() {
    lines := parseLines("t PATCH /a 200 1 1ms").Err{panic}
    assertEq(lines[0].method, Method.Other)
}

#[test]
reportsTheLine() => assert(parseLines("\nt GET /a 2oo 1 1ms") is Err(.BadNumber(line: 2, field: "status")))

#[test]
reportsMissingFields() => assert(parseLines("t GET /a") is Err(.MissingField(line: 1, field: "status")))

#[test]
summarizes() {
    lines := parseLines(SAMPLE).Err{panic}
    s := summarize(&lines)
    assertEq((s.requests, s.errors, s.bytes), (3, 1, 5350))
    assertEq((s.p50Ms, s.p99Ms), (48, 310))
    assertEq((s.topPaths[0].path, s.topPaths[0].hits), ("/pricing", 2))
}

#[test]
bucketsLatencies() {
    a := analyse(SAMPLE).Err{panic}
    assertEq(a.buckets, [dyn]u64.[0, 1, 1, 0, 0, 1, 0])          // 12 < 25, 48 < 50, 310 < 1000
}
