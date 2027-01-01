//! What `sol` itself says, all of it on the error stream: standard output belongs to the program.

use std::io::IsTerminal;

use ast::CrateId;
use compiler::{Compiler, TestRun};
use faults::{DisplayErrorMode, Faultable};
use utils::span::SourceMap;

use crate::cli::ColorChoice;

/// How to get a `sol` that builds.
pub(crate) const INSTALL_WITH_LLVM: &str = "cargo install --path crates/sol --features llvm";

/// Why a command ends with status 1.
#[derive(Debug)]
pub(crate) enum Failure {
    /// The faults that say why were written already.
    Shown,
    Message(String),
}

pub(crate) struct Report {
    mode: DisplayErrorMode,
}

impl Report {
    pub(crate) fn new(color: ColorChoice) -> Self {
        let colored = match color {
            ColorChoice::Always => true,
            ColorChoice::Never => false,
            ColorChoice::Auto => {
                std::io::stderr().is_terminal()
                    && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
            }
        };
        let mode = DisplayErrorMode::NONE.add(DisplayErrorMode::WITH_PREVIEW);
        let mode = if colored {
            mode.add(DisplayErrorMode::WITH_COLOR)
        } else {
            mode
        };
        Self { mode }
    }

    pub(crate) fn say(&self, message: impl std::fmt::Display) {
        eprintln!("{message}");
    }

    pub(crate) fn fault<T: std::fmt::Display, F: Faultable<T>>(
        &self,
        fault: &F,
        sources: &SourceMap,
    ) {
        eprintln!("{}", fault.to_display(sources, self.mode));
    }

    /// What [`Report::fault`] would say, for what is written elsewhere.
    pub(crate) fn shown<T: std::fmt::Display, F: Faultable<T>>(
        &self,
        fault: &F,
        sources: &SourceMap,
    ) -> String {
        fault.to_display(sources, self.mode).to_string()
    }

    /// Every fault the compiler has, warnings too.
    pub(crate) fn compiler_faults(&self, compiler: &Compiler) {
        let sources = compiler.ast_context().sources();
        for fault in compiler.faults() {
            eprintln!("{}", fault.display(sources, self.mode));
        }
    }

    pub(crate) fn compile_fault(&self, compiler: &Compiler, fault: &compiler::CompileFault) {
        let sources = compiler.ast_context().sources();
        eprintln!("{}", fault.display(sources, self.mode));
    }

    /// The faults of `std` itself, for a program that could not be built or run through no fault of its own.
    pub(crate) fn standard_faults(&self, compiler: &Compiler, krate: CrateId) {
        self.compiler_faults(&compiler.faults_of_standard(krate));
    }

    /// [`Report::standard_faults`] for a test that did not run to its end, written into `output`.
    pub(crate) fn test_standard_faults(
        &self,
        compiler: &Compiler,
        run: &TestRun,
        output: &mut Vec<u8>,
    ) {
        let checked = compiler.faults_behind_test(run);
        let sources = checked.ast_context().sources();
        for fault in checked.faults() {
            output.extend(format!("{}\n", fault.display(sources, self.mode)).into_bytes());
        }
    }

    pub(crate) fn failure(&self, failure: &Failure) {
        if let Failure::Message(message) = failure {
            eprintln!("error: {message}");
        }
    }
}
