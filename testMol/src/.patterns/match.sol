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

bindings(value int) int {
    return match value {
        x @ 3..=9 => x,
        y @ (1 | 2) => y,
        mut z => z,
        _ => 0,
    }
}

variants(shape Shape) int {
    return match shape {
        .Empty => 0,
        .Circle(r) => r * r * 3,
        .Rect(w, h) if w == h => w * w,
        .Rect(w, h) => w * h,
    }
}

qualified(shape Shape) int {
    return match shape {
        Shape.Empty => 0,
        Shape.Circle(_) => 1,
        Shape.Rect(w: 0, ..) => 2,
        Shape.Rect(w:, h:) => w + h,
    }
}

prelude(opt ?int, res Res<int, str>) int {
    first := match opt { Some(n) => n, None => 0 }
    second := match res { Ok(v) => v, Err(_) => 0 }
    third := match &opt { Some(n) => *n, None => 0 }
    fourth := match optionReference { &Some(n) => n, &None => 0 }
    return first + second + third + fourth
}

tuples(pair (int, int)) int {
    return match pair {
        (0, _) => 1,
        (x, 1..5) => x,
        (x, 0) | (0, x) => x,
        (a, b) => a + b,
    }
}

nested(token Token) int {
    return match token {
        .Symbol(.Plus | .Minus) => 1,
        .Field(..) => 2,
        .Number(n, _) => n,
        n @ (A | B) => 3,
        () => 4,
        _ => 0,
    }
}

structs(run Run) int {
    return match run {
        Run{result, faults: [], ..} => result,
        Run{faults, ..} => faults.len(),
    }
}

namedTuples(record (id int, name str)) int {
    return match record {
        {id: 0, ..} => 0,
        {id, name: "a"} => id,
        {id, ..} => id,
    }
}

slices(items [&]int) int {
    return match items {
        [] => 0,
        [one] => one,
        [first, ..rest] => first + rest.len(),
        [.., last] => last,
    }
}

constants(value int) int {
    return match value {
        MAX => 1,
        Limits.MIN..=Limits.MAX => 2,
        MIN..=MAX => 3,
        'a'..='z' => 4,
        _ => 5,
    }
}

// arm bodies: a block, an expression, an assignment, a jump
bodies(value int) {
    match value {
        0 => { first() },
        1 => second(),
        2 => total = value,
        3 => return,
        4 => continue,
        5 => break,
        6 => {
            a := 1
            b := 2
            a + b
        }
        _ => third(),
    }
}

// an empty match, a match as an operand, trailing comma optional
emptyMatch(value Never) { match value { } }
asOperand(a int) int => match a { 0 => 1, _ => 2 } + 1
noTrailingComma(a int) int => match a { 0 => 1, _ => 2 }
