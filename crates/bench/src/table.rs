//! A table as `scripts/count_lines.py` prints one: the names to the left, the numbers to the right, two spaces
//! between, a line of dashes under the headers.

/// Prints the table; its first `names` columns are to the left.
pub fn print(title: &str, names: usize, headers: &[String], rows: &[Vec<String>]) {
    print!("{}", render(title, names, headers, rows));
}

pub fn render(title: &str, names: usize, headers: &[String], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = headers.iter().map(|it| it.chars().count()).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let line = |row: &[String]| {
        let cells: Vec<String> = row
            .iter()
            .zip(&widths)
            .enumerate()
            .map(|(column, (cell, &width))| match column < names {
                true => format!("{cell:<width$}"),
                false => format!("{cell:>width$}"),
            })
            .collect();
        cells.join("  ").trim_end().to_owned() + "\n"
    };
    let dashes: Vec<String> = widths.iter().map(|&width| "-".repeat(width)).collect();
    let mut text = format!("\n{title}\n\n");
    text += &line(headers);
    text += &line(&dashes);
    for row in rows {
        text += &line(row);
    }
    text
}

/// Milliseconds, with as many decimals as a short time needs.
pub fn milliseconds(nanoseconds: u64) -> String {
    let ms = nanoseconds as f64 / 1e6;
    match ms {
        _ if ms >= 100.0 => format!("{ms:.0}"),
        _ if ms >= 10.0 => format!("{ms:.1}"),
        _ => format!("{ms:.2}"),
    }
}

/// `after` against `before`, in percent; `·` where both are too short to say anything.
pub fn change(before: u64, after: u64) -> String {
    const NOISE: u64 = 100_000; // 0.1 ms
    if before < NOISE && after < NOISE {
        return "·".into();
    }
    if before == 0 {
        return "new".into();
    }
    let percent = (after as f64 - before as f64) / before as f64 * 100.0;
    format!("{percent:+.0}%")
}
