//! Patterns outside `match` (GRAMMAR 4.1, 5.5, 5.10): declarations, `for` heads and closure parameters.

declare() {
    (a, mut b) := pair
    (first, (second, third)) := nested
    {id, name: label} := record
    Run{result, faults, ..} := run(source)
    Wrapper(inner) := wrapped
    [x, y, z] := &triple
    [head, ..tail] := &list
    Point{x: px, y: py} := point
}

loops() {
    for (index, value) in pairs { }
    for (key, (low, high)) in ranges { }
    for {id, ..} in records { }
    for Point{x, y} in points { }
    for [a, b] in rows { }
    for index, (left, right) in pairs { }
    for mut value in values { }
    for &item in references { }
}

closures() {
    destructured := Fn{(i, _) => i}
    typed := Fn{(a, b) (int, int) => a + b}
    named := Fn{{id, name} => id}
    structural := Fn{Point{x, y} => x + y}
}

// references in patterns
references() {
    match opt { &Some(n) => n, &mut None => 0, _ => 0 }
    for &(a, b) in pairs { }
}
