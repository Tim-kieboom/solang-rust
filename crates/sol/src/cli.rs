//! The command line (PROJECT.md 2).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(name = "sol", version, about = "Builds and runs sol projects")]
pub(crate) struct Cli {
    /// Whether faults are coloured
    #[arg(long, global = true, value_enum, default_value_t)]
    pub(crate) color: ColorChoice,
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Clone, Copy, Default, ValueEnum)]
pub(crate) enum ColorChoice {
    /// In a terminal, unless `NO_COLOR` is set
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Make a folder with a new project in it
    New {
        folder: PathBuf,
        #[command(flatten)]
        options: NewOptions,
    },
    /// Make a project in the current folder
    Init {
        #[command(flatten)]
        options: NewOptions,
    },
    /// Find the faults and build nothing
    Check {
        /// Also read the test files
        #[arg(long)]
        tests: bool,
        #[command(flatten)]
        project: ProjectArgument,
    },
    /// Build the executable in `target/`
    Build {
        /// Optimize, into `target/release/`
        #[arg(long)]
        release: bool,
        #[command(flatten)]
        project: ProjectArgument,
    },
    /// Build the program and start it
    Run(RunArguments),
    /// Run the tests of the project, in the interpreter
    Test {
        #[command(flatten)]
        project: ProjectArgument,
    },
    /// Remove `target/`
    Clean {
        #[command(flatten)]
        project: ProjectArgument,
    },
    /// Say what a fault means, with a wrong and a right example
    Explain { fault: String },
}

#[derive(Debug, Args)]
pub(crate) struct NewOptions {
    /// A library, with `src/lib.sol`
    #[arg(long, conflicts_with = "bin")]
    pub(crate) lib: bool,
    /// A program, with `src/main.sol` (the default)
    #[arg(long)]
    bin: bool,
    /// The name of the crate, when the folder's is not one a crate can have
    #[arg(long)]
    pub(crate) name: Option<String>,
}

#[derive(Debug, Args)]
pub(crate) struct ProjectArgument {
    /// Look for `Sol.toml` from this folder, not from the current one
    #[arg(long, value_name = "FOLDER")]
    project: Option<PathBuf>,
}

impl ProjectArgument {
    pub(crate) fn path(&self) -> Option<&Path> {
        self.project.as_deref()
    }
}

#[derive(Debug, Args)]
pub(crate) struct RunArguments {
    /// Optimize
    #[arg(long)]
    pub(crate) release: bool,
    /// Run `main` in the interpreter of the compiler: no LLVM and no linker, but much slower
    #[arg(long)]
    pub(crate) interpret: bool,
    #[command(flatten)]
    pub(crate) project: ProjectArgument,
    /// The arguments of the program
    #[arg(last = true)]
    pub(crate) arguments: Vec<OsString>,
}
