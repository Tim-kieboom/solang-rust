//! Patterns outside `match` (GRAMMAR 4.1, 5.5, 5.10): declarations, `for` heads and closure parameters.

declare() {
    (a, mut b) := pair
    Wrapper(inner) := wrapped
}

loops() {
    for (index, value) in pairs { }
    for index, (left, right) in pairs { }
    for mut value in values { }
}
