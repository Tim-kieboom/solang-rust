//! Match (GRAMMAR 5.6): every kind of pattern, guards, or-patterns and arm bodies.

literalsAndRanges(count int) int {
    return match count {
        0 => 10,
        1 | 2 => 20,
        3..=9 => 30,
        10..20 => 35,
        n if n > 100 => 40,
        -1 => 50,
        -5..=-2 => 55,
        _ => 60,
    }
}

tuplePatterns(pair (int, int)) int {
    return match pair {
        (0, _) => 1,
        (x, 1..5) => x,
        (x, 0) | (0, x) => x,
        (a, b) => a + b,
    }
}

// an empty match, a match as an operand, trailing comma optional
emptyMatch(value Never) { match value { } }
asOperand(a int) int => match a { 0 => 1, _ => 2 } + 1
noTrailingComma(a int) int => match a { 0 => 1, _ => 2 }
