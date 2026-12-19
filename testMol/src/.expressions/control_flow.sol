//! Control flow (GRAMMAR 5.4, 5.5, 5.17, 5.37): `if`, `for`, `limit`, labels, `break`, `continue`.

conditions() {
    if true {
        inner := 1
    } else if false {
        inner2 := 1
    } else {
        inner3 := 1
    }

    larger := if a > b { a } else { b }
    optional := if a { 1 }
    nested := if a { if b { 1 } else { 2 } } else { 3 }
    withStruct := if (point == Point{x: 1, y: 2}) { 1 } else { 2 }
}

loops() {
    for {
        count += 1
    }

    for running {
        count -= 1
    }

    for el in array {
        a := el
    }

    for i, el in array {
        index := i
    }

    for mut el in array {
        el += 1
    }

    for i in 0..10 {
        count += i
    }

    for _ in 0..=3 {
        count += 1
    }

    for (key, value) in pairs {
        count += 1
    }

    for {name, ..} in records {
        count += 1
    }

    for running limit 100 { count += 1 }
    for el in array limit 10 { count += el }
    for limit 5 { count += 1 }
}

labels() {
    'outer: for row in rows {
        for cell in row {
            if cell == 0 { break 'outer }
            if cell == 1 { continue 'outer }
        }
    }

    'retry: for {
        break 'retry
    }

    found := 'search: {
        for row in grid {
            for cell in row {
                if cell.hit { break 'search .Some(cell) }
            }
        }
        .None
    }
}

jumps() {
    for el in array {
        if el == 0 { continue }
        if el == 1 { break }
        if el == 2 { return }
    }

    value := for {
        break 1
    }
}
