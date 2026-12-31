//! `bench compile` (benchmark plan, step 3): compiles each file of the corpus a few rounds, each entry in a
//! process of its own so that its peak memory is its own, and prints the median and the fastest time of each
//! stage, the peak memory and, for the generated shapes, how the time grows from n to 4n.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use compiler::{Compiler, Mode, Timings};

use crate::corpus::{self, MULTIPLES};
use crate::json::Json;
use crate::table;

/// What is compiled: `std` alone, or a package after `std`.
#[derive(Debug, Clone)]
pub struct Entry {
    /// what the tables call it
    pub name: String,
    /// `None` for `std` alone
    pub package: Option<(String, PathBuf)>,
}

/// The median and the fastest of the rounds, in nanoseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stat {
    pub median: u64,
    pub fastest: u64,
}

impl Stat {
    pub(crate) fn of(mut values: Vec<u64>) -> Self {
        values.sort_unstable();
        let Some(&fastest) = values.first() else {
            return Self::default();
        };
        let middle = values.len() / 2;
        let median = match values.len() % 2 {
            0 => (values[middle - 1] + values[middle]) / 2,
            _ => values[middle],
        };
        Self { median, fastest }
    }
}

/// What the rounds of one entry measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measured {
    pub name: String,
    /// by stage, in the order they run
    pub stages: Vec<(String, Stat)>,
    /// the whole compile, what the stages do not count too
    pub total: Stat,
    pub peak_kib: Option<u64>,
    /// the errors and warnings of a round
    pub faults: usize,
}

/// The names of the stages, in the order they run.
pub fn stage_names() -> Vec<String> {
    Timings::default()
        .stages()
        .map(|(stage, _)| stage.name().to_owned())
        .collect()
}

/// `std` alone, the two samples, then the generated shapes, each at n, 2n and 4n.
pub fn entries(root: &Path, shapes: &[(corpus::Shape, Vec<PathBuf>)]) -> Vec<Entry> {
    let sample = |name: &str| Entry {
        name: format!("testSolang/{name}"),
        package: Some((name.to_owned(), root.join("testSolang").join(name))),
    };
    let mut entries = vec![
        Entry {
            name: "std".into(),
            package: None,
        },
        sample("sol"),
        sample("compiler"),
    ];
    for (shape, packages) in shapes {
        for (multiple, folder) in MULTIPLES.iter().zip(packages) {
            entries.push(Entry {
                name: shape.package(*multiple),
                package: Some(("shape".into(), folder.clone())),
            });
        }
    }
    entries
}

/// One round in this process: the time of each stage and of the whole, and the faults. For a package, what
/// `std` took is left out.
pub(crate) fn round(entry: &Entry) -> (Vec<u64>, u64, usize) {
    let started = Instant::now();
    let mut compiler = Compiler::new(Mode::Normal);
    let standard = compiler.load_standard();
    let after_standard = (compiler.timings(), started.elapsed());
    let (timings, total) = match &entry.package {
        None => (
            compiler.timings().stages().map(|(_, took)| took).collect(),
            started.elapsed(),
        ),
        Some((name, folder)) => {
            let _ = compiler.compile_crate(name, folder);
            let (before, standard_took) = after_standard;
            let stages = compiler
                .timings()
                .stages()
                .zip(before.stages())
                .map(|((_, now), (_, then))| now.saturating_sub(then))
                .collect::<Vec<Duration>>();
            (stages, started.elapsed().saturating_sub(standard_took))
        }
    };
    if let Err(fault) = standard {
        eprintln!("bench: std did not load: {fault:?}");
    }
    let nanos = |took: Duration| u64::try_from(took.as_nanos()).unwrap_or(u64::MAX);
    (
        timings.into_iter().map(nanos).collect(),
        nanos(total),
        compiler.faults().len(),
    )
}

/// `bench one`: the rounds of one entry in this process, printed as lines for [`measure`] to read.
pub fn run_one(entry: &Entry, rounds: usize) {
    let mut faults = 0;
    for _ in 0..rounds {
        let (stages, total, found) = round(entry);
        faults = found;
        let stages: Vec<String> = stages.iter().map(u64::to_string).collect();
        println!("round {total} {}", stages.join(" "));
    }
    println!("faults {faults}");
    if let Some(peak) = crate::memory::peak_kib() {
        println!("peak {peak}");
    }
}

/// Runs `bench one` for `entry` in a process of its own and reads what it printed.
pub fn measure(entry: &Entry, rounds: usize) -> Result<Measured, String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut command = Command::new(executable);
    command.args(["one", &entry.name, "--rounds", &rounds.to_string()]);
    if let Some((name, folder)) = &entry.package {
        command.arg("--package").arg(name).arg(folder);
    }
    let output = command.output().map_err(|error| error.to_string())?;
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{} failed: {}", entry.name, errors.trim()));
    }
    parse_one(&entry.name, &String::from_utf8_lossy(&output.stdout))
}

/// What [`run_one`] printed, as a [`Measured`].
pub fn parse_one(name: &str, printed: &str) -> Result<Measured, String> {
    let names = stage_names();
    let mut totals = Vec::new();
    let mut by_stage = vec![Vec::new(); names.len()];
    let (mut faults, mut peak_kib) = (0, None);
    for line in printed.lines() {
        let mut words = line.split_whitespace();
        let numbers = |words: std::str::SplitWhitespace| {
            words
                .map(|word| {
                    word.parse::<u64>()
                        .map_err(|_| format!("`{line}` from {name}"))
                })
                .collect::<Result<Vec<_>, _>>()
        };
        match words.next() {
            Some("round") => {
                let numbers = numbers(words)?;
                let Some((&total, stages)) = numbers.split_first() else {
                    return Err(format!("`{line}` from {name}"));
                };
                totals.push(total);
                for (values, &took) in by_stage.iter_mut().zip(stages) {
                    values.push(took);
                }
            }
            Some("faults") => {
                faults = numbers(words)?.first().copied().unwrap_or_default() as usize
            }
            Some("peak") => peak_kib = numbers(words)?.first().copied(),
            _ => (),
        }
    }
    if totals.is_empty() {
        return Err(format!("{name} printed no round"));
    }
    Ok(Measured {
        name: name.to_owned(),
        stages: names
            .into_iter()
            .zip(by_stage.into_iter().map(Stat::of))
            .collect(),
        total: Stat::of(totals),
        peak_kib,
        faults,
    })
}

/// The tables of the median and the fastest of each stage, with the peak memory.
pub fn print_times(results: &[Measured], rounds: usize) {
    let names = stage_names();
    let headers = |last: &[&str]| {
        std::iter::once("entry".to_owned())
            .chain(names.iter().cloned())
            .chain(last.iter().map(|it| (*it).to_owned()))
            .collect::<Vec<_>>()
    };
    let row = |measured: &Measured, of: fn(&Stat) -> u64| {
        std::iter::once(measured.name.clone())
            .chain(
                measured
                    .stages
                    .iter()
                    .map(|(_, stat)| table::milliseconds(of(stat))),
            )
            .chain([table::milliseconds(of(&measured.total))])
            .collect::<Vec<_>>()
    };
    let median: Vec<_> = results
        .iter()
        .map(|measured| {
            let mut cells = row(measured, |stat| stat.median);
            let peak = measured
                .peak_kib
                .map_or("?".into(), |kib| format!("{:.0}", kib as f64 / 1024.0));
            cells.push(peak);
            cells.push(measured.faults.to_string());
            cells
        })
        .collect();
    table::print(
        &format!("median of {rounds} rounds, ms (a package without what `std` took)"),
        1,
        &headers(&["total", "peak MiB", "faults"]),
        &median,
    );
    let fastest: Vec<_> = results
        .iter()
        .map(|measured| row(measured, |stat| stat.fastest))
        .collect();
    table::print(
        &format!("fastest of {rounds} rounds, ms"),
        1,
        &headers(&["total"]),
        &fastest,
    );
}

/// For each generated shape, the median total at n, 2n and 4n, the time at 4n over that at n, and the stage
/// that grows the most: about 4 for what grows with its input.
pub fn print_growth(results: &[Measured]) {
    let by_name: BTreeMap<&str, &Measured> = results
        .iter()
        .map(|measured| (measured.name.as_str(), measured))
        .collect();
    let mut rows = Vec::new();
    for shape in corpus::SHAPES {
        let sizes: Option<Vec<&Measured>> = MULTIPLES
            .iter()
            .map(|&multiple| by_name.get(shape.package(multiple).as_str()).copied())
            .collect();
        let Some(sizes) = sizes else {
            continue;
        };
        let (small, large) = (sizes[0], sizes[sizes.len() - 1]);
        let ratio = |before: u64, after: u64| after as f64 / before.max(1) as f64;
        let worst = small
            .stages
            .iter()
            .zip(&large.stages)
            .filter(|((_, before), _)| before.median >= 100_000)
            .map(|((name, before), (_, after))| (name, ratio(before.median, after.median)))
            .max_by(|left, right| left.1.total_cmp(&right.1));
        let mut row = vec![shape.name.to_owned(), shape.about.to_owned()];
        row.extend(sizes.iter().map(|it| table::milliseconds(it.total.median)));
        row.push(format!(
            "{:.1}",
            ratio(small.total.median, large.total.median)
        ));
        row.push(worst.map_or("·".into(), |(name, ratio)| format!("{name} {ratio:.1}")));
        rows.push(row);
    }
    if rows.is_empty() {
        return;
    }
    let headers = [
        "shape",
        "guards",
        "n ms",
        "2n ms",
        "4n ms",
        "4n / n",
        "most grown stage",
    ];
    table::print(
        "growth of the generated shapes, median total",
        2,
        &headers.map(String::from),
        &rows,
    );
}

/// The results as JSON, for `--save`.
pub fn to_json(results: &[Measured], rounds: usize) -> Json {
    let stat = |stat: &Stat| {
        Json::Object(BTreeMap::from([
            ("median".into(), Json::Number(stat.median)),
            ("fastest".into(), Json::Number(stat.fastest)),
        ]))
    };
    let entries = results
        .iter()
        .map(|measured| {
            let mut fields = BTreeMap::from([
                ("name".into(), Json::Text(measured.name.clone())),
                ("total".into(), stat(&measured.total)),
                ("faults".into(), Json::Number(measured.faults as u64)),
                (
                    "stages".into(),
                    Json::Array(
                        measured
                            .stages
                            .iter()
                            .map(|(name, it)| {
                                let Json::Object(mut fields) = stat(it) else {
                                    unreachable!()
                                };
                                fields.insert("stage".into(), Json::Text(name.clone()));
                                Json::Object(fields)
                            })
                            .collect(),
                    ),
                ),
            ]);
            if let Some(peak) = measured.peak_kib {
                fields.insert("peak_kib".into(), Json::Number(peak));
            }
            Json::Object(fields)
        })
        .collect();
    Json::Object(BTreeMap::from([
        ("rounds".into(), Json::Number(rounds as u64)),
        ("entries".into(), Json::Array(entries)),
    ]))
}

/// What [`to_json`] wrote, read back.
pub fn from_json(json: &Json) -> Result<Vec<Measured>, String> {
    let bad = || "not results that `--save` wrote".to_owned();
    let stat = |json: &Json| -> Result<Stat, String> {
        Ok(Stat {
            median: json.get("median").and_then(Json::number).ok_or_else(bad)?,
            fastest: json.get("fastest").and_then(Json::number).ok_or_else(bad)?,
        })
    };
    let entries = json.get("entries").and_then(Json::array).ok_or_else(bad)?;
    entries
        .iter()
        .map(|entry| {
            let stages = entry.get("stages").and_then(Json::array).ok_or_else(bad)?;
            Ok(Measured {
                name: entry
                    .get("name")
                    .and_then(Json::text)
                    .ok_or_else(bad)?
                    .to_owned(),
                stages: stages
                    .iter()
                    .map(|it| {
                        let name = it.get("stage").and_then(Json::text).ok_or_else(bad)?;
                        Ok((name.to_owned(), stat(it)?))
                    })
                    .collect::<Result<_, String>>()?,
                total: stat(entry.get("total").ok_or_else(bad)?)?,
                peak_kib: entry.get("peak_kib").and_then(Json::number),
                faults: entry
                    .get("faults")
                    .and_then(Json::number)
                    .unwrap_or_default() as usize,
            })
        })
        .collect()
}

/// The change of the median of each stage, the total and the peak memory, from `before` to `now`, for the
/// entries both have.
pub fn print_compare(name: &str, before: &[Measured], now: &[Measured]) {
    let names = stage_names();
    let before: BTreeMap<&str, &Measured> =
        before.iter().map(|it| (it.name.as_str(), it)).collect();
    let rows: Vec<Vec<String>> = now
        .iter()
        .filter_map(|measured| {
            let old = before.get(measured.name.as_str())?;
            let old_stages: BTreeMap<&str, &Stat> = old
                .stages
                .iter()
                .map(|(name, stat)| (name.as_str(), stat))
                .collect();
            let mut row = vec![measured.name.clone()];
            row.extend(measured.stages.iter().map(|(stage, stat)| {
                old_stages
                    .get(stage.as_str())
                    .map_or("new".into(), |old| table::change(old.median, stat.median))
            }));
            row.push(table::change(old.total.median, measured.total.median));
            row.push(match (old.peak_kib, measured.peak_kib) {
                (Some(old), Some(now)) => {
                    let percent = (now as f64 - old as f64) / old.max(1) as f64 * 100.0;
                    format!("{percent:+.0}%")
                }
                _ => "?".into(),
            });
            Some(row)
        })
        .collect();
    let headers: Vec<String> = std::iter::once("entry".to_owned())
        .chain(names)
        .chain(["total".to_owned(), "peak".to_owned()])
        .collect();
    table::print(
        &format!("change of the median against `{name}` (· where both are under 0.1 ms)"),
        1,
        &headers,
        &rows,
    );
}
