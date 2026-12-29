//! `sol new` and `sol init`.

use std::path::Path;
use std::process::ExitCode;

use utils::span::{SourceMap, Span};

use crate::cli::NewOptions;
use crate::manifest::{self, EDITION, FILE_NAME, Kind};
use crate::project;
use crate::report::{Failure, Report};

const IGNORED: &str = "/target\n";
const PROGRAM: &str = "pub main() {\n    println(\"hello, world\")\n}\n";
const LIBRARY: &str = "/// The sum of `a` and `b`.\npub add(a int, b int) int => a + b\n";

pub(crate) fn new(
    folder: &Path,
    options: &NewOptions,
    report: &Report,
) -> Result<ExitCode, Failure> {
    let taken = match std::fs::read_dir(folder) {
        Ok(mut entries) => entries.next().is_some(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(io_failure(folder, &error)),
    };
    if taken {
        return Err(Failure::Message(format!(
            "`{}` is not empty: `sol init` in it makes a project of what is there",
            folder.display()
        )));
    }
    // the name is checked before anything is made
    let absolute = std::path::absolute(folder).map_err(|error| io_failure(folder, &error))?;
    let name = crate_name(&absolute, options, report)?;
    write_project(folder, &name, kind_of(options))?;
    report.say(format_args!("made `{name}` in {}", folder.display()));
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn init(options: &NewOptions, report: &Report) -> Result<ExitCode, Failure> {
    let current = project::current_folder()?;
    if current.join(FILE_NAME).exists() {
        return Err(Failure::Message(format!(
            "there is a `{FILE_NAME}` here already"
        )));
    }
    let name = crate_name(&current, options, report)?;
    write_project(Path::new(""), &name, kind_of(options))?;
    report.say(format_args!("made `{name}` here"));
    Ok(ExitCode::SUCCESS)
}

fn kind_of(options: &NewOptions) -> Kind {
    if options.lib { Kind::Lib } else { Kind::Bin }
}

/// What `--name` says, else the name of the folder.
fn crate_name(folder: &Path, options: &NewOptions, report: &Report) -> Result<String, Failure> {
    let name = match &options.name {
        Some(name) => name.clone(),
        None => folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    if manifest::is_crate_name(&name) {
        return Ok(name);
    }
    let fault = manifest::bad_crate_name(&name, Span::new_error());
    report.fault(&fault, &SourceMap::new());
    report.say("give the crate a name with `--name`");
    Err(Failure::Shown)
}

/// Writes the files of a project that are not there.
fn write_project(folder: &Path, name: &str, kind: Kind) -> Result<(), Failure> {
    let manifest = format!(
        "[info]\nname = \"{name}\"\nkind = \"{}\"\nversion = \"0.1.0\"\nedition = \"{EDITION}\"\n",
        kind.as_str()
    );
    let source = folder.join("src");
    std::fs::create_dir_all(&source).map_err(|error| io_failure(&source, &error))?;
    write_missing(&folder.join(FILE_NAME), &manifest)?;
    write_missing(&folder.join(".gitignore"), IGNORED)?;

    // a `.sol` next to a `.gol` of the same package would be `MixedPackage`
    let root = source.join(kind.root_file());
    if root.with_extension("gol").exists() {
        return Ok(());
    }
    let text = match kind {
        Kind::Bin => PROGRAM,
        Kind::Lib => LIBRARY,
    };
    write_missing(&root.with_extension("sol"), text)
}

fn write_missing(path: &Path, text: &str) -> Result<(), Failure> {
    if path.exists() {
        return Ok(());
    }
    std::fs::write(path, text).map_err(|error| io_failure(path, &error))
}

fn io_failure(path: &Path, error: &std::io::Error) -> Failure {
    Failure::Message(format!("`{}`: {error}", path.display()))
}
