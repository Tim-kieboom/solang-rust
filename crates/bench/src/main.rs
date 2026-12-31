//! Benchmarks of the compiler (docs/TODO.md, "Benchmarks"): a corpus of sol programs that only benchmarks read,
//! and a harness that compiles it and prints how long each stage took.
//!
//! ```text
//! cargo run --release -p bench -- generate [--scale k]   # write the generated shapes into bench/generated/
//! cargo run --release -p bench -- compile [--rounds r] [--scale k] [--only text] [--save name] [--compare name]
//! ```
//!
//! Times depend on the machine: compare them on one machine, before and after a change (`--save`, then
//! `--compare`). What does not depend on it, the counts of the stages, is guarded by tests in `crates/compiler`.

mod corpus;
mod harness;
mod json;
mod memory;
mod table;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use harness::Entry;
use json::Json;

const USAGE: &str = "usage:
  bench generate [--scale k]
  bench compile [--rounds r] [--scale k] [--only text] [--save name] [--compare name]";

/// The root of the repository.
fn root() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().unwrap_or(root)
}

/// Where the generated shapes are written; `bench/.gitignore` keeps it out of git.
fn generated_folder() -> PathBuf {
    root().join("bench").join("generated")
}

/// Where `--save name` writes and `--compare name` reads.
fn saved(name: &str) -> PathBuf {
    root()
        .join("target")
        .join("bench")
        .join(format!("{name}.json"))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("bench: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[String]) -> Result<(), String> {
    let Some((command, rest)) = arguments.split_first() else {
        return Err(USAGE.into());
    };
    let scale = flag(rest, "--scale")?.map_or(Ok(1), |it| number(&it))?;
    match command.as_str() {
        "generate" => {
            let folder = generated_folder();
            let written = corpus::generate(&folder, scale).map_err(|error| error.to_string())?;
            for (shape, packages) in written {
                println!(
                    "{:<14} {} packages, {}",
                    shape.name,
                    packages.len(),
                    shape.about
                );
            }
            println!("in {}", folder.display());
            Ok(())
        }
        "compile" => compile(rest, scale),
        // what `compile` runs in a process of its own for each entry
        "one" => {
            let name = rest.first().ok_or(USAGE)?;
            let rounds = flag(rest, "--rounds")?.map_or(Ok(5), |it| number(&it))?;
            let package = match rest.iter().position(|it| it == "--package") {
                Some(at) => match (rest.get(at + 1), rest.get(at + 2)) {
                    (Some(package), Some(folder)) => Some((package.clone(), PathBuf::from(folder))),
                    _ => return Err("--package needs a name and a folder".into()),
                },
                None => None,
            };
            let entry = Entry {
                name: name.clone(),
                package,
            };
            harness::run_one(&entry, rounds);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn compile(arguments: &[String], scale: usize) -> Result<(), String> {
    let rounds = flag(arguments, "--rounds")?.map_or(Ok(5), |it| number(&it))?;
    let only = flag(arguments, "--only")?;
    let save = flag(arguments, "--save")?;
    let compare = flag(arguments, "--compare")?;
    // read first: a name that is not there should not cost a run
    let before = compare.as_deref().map(load).transpose()?;

    let shapes = corpus::generate(&generated_folder(), scale).map_err(|error| error.to_string())?;
    let entries: Vec<Entry> = harness::entries(&root(), &shapes)
        .into_iter()
        .filter(|entry| only.as_deref().is_none_or(|only| entry.name.contains(only)))
        .collect();
    if cfg!(debug_assertions) {
        eprintln!("bench: a debug build; run it with `--release` for times worth comparing");
    }
    let mut results = Vec::new();
    for entry in &entries {
        eprintln!("compiling {} ..", entry.name);
        match harness::measure(entry, rounds) {
            Ok(measured) => results.push(measured),
            Err(message) => eprintln!("bench: {message}"),
        }
    }
    harness::print_times(&results, rounds);
    harness::print_growth(&results);
    if let (Some(name), Some(before)) = (&compare, &before) {
        harness::print_compare(name, before, &results);
    }
    if let Some(name) = save {
        let path = saved(&name);
        write(&path, &harness::to_json(&results, rounds))?;
        println!("\nsaved to {}", path.display());
    }
    Ok(())
}

fn load(name: &str) -> Result<Vec<harness::Measured>, String> {
    let path = saved(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let json = Json::parse(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    harness::from_json(&json).map_err(|error| format!("{}: {error}", path.display()))
}

fn write(path: &Path, json: &Json) -> Result<(), String> {
    let mut text = String::new();
    json.write(&mut text, 0);
    text.push('\n');
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// The value after `name` in `arguments`, if it is there.
fn flag(arguments: &[String], name: &str) -> Result<Option<String>, String> {
    let Some(at) = arguments.iter().position(|it| it == name) else {
        return Ok(None);
    };
    match arguments.get(at + 1) {
        Some(value) => Ok(Some(value.clone())),
        None => Err(format!("{name} needs a value")),
    }
}

fn number(text: &str) -> Result<usize, String> {
    text.parse()
        .ok()
        .filter(|&it| it > 0)
        .ok_or_else(|| format!("`{text}` is not a positive number"))
}

#[cfg(test)]
mod tests;
