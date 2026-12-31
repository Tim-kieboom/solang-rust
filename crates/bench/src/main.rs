//! Benchmarks of the compiler (docs/TODO.md, "Benchmarks"): a corpus of sol programs that only benchmarks read.
//!
//! ```text
//! cargo run --release -p bench -- generate [--scale k]   # write the generated shapes into bench/generated/
//! ```

mod corpus;

use std::path::PathBuf;
use std::process::ExitCode;

/// The root of the repository.
fn root() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().unwrap_or(root)
}

/// Where the generated shapes are written; `bench/.gitignore` keeps it out of git.
fn generated_folder() -> PathBuf {
    root().join("bench").join("generated")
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
    match arguments.split_first() {
        Some((command, rest)) if command == "generate" => {
            let scale = flag(rest, "--scale")?.map_or(Ok(1), |it| number(&it))?;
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
        _ => Err("usage: bench generate [--scale k]".into()),
    }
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
