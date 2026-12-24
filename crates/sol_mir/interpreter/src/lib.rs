//! The interpreter: runs MIR on byte-addressed memory with the layouts of the target (pipeline plan, "The first
//! executor is a MIR interpreter").

mod host;
mod machine;
mod operator;

use collect::DefId;
use layout::CrateLayouts;
use mir::{AssertKind, Mir};
use thir::Thir;
use vocab::Target;

/// What is run: every crate that may be called into.
#[derive(Debug, Clone)]
pub struct Program<'a> {
    pub crates: Vec<Unit<'a>>,
    pub target: Target,
    /// how many blocks may run before the run is ended, so that an endless loop ends
    pub step_limit: u64,
}

/// A limit that a program which ends does not come near.
pub const STEP_LIMIT: u64 = 100_000_000;

/// One compiled crate. Its types have ids of their own, which only its parts can read.
#[derive(Debug, Clone, Copy)]
pub struct Unit<'a> {
    pub mir: &'a Mir,
    /// what the named types hold
    pub items: &'a Thir,
    pub layouts: &'a CrateLayouts,
}

/// A value without parts, or a text: what a run can return.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    None,
    Bool(bool),
    Char(char),
    Int(i128),
    Uint(u128),
    Float(f64),
    /// what a `&str` shows
    Str(Box<str>),
}

/// Why a run ended early.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// a failed check (GRAMMAR 5.15)
    Panic(AssertKind),
    /// more blocks run than [`Program::step_limit`]
    StepLimit,
    /// calls nested deeper than the machine allows
    StackOverflow,
    /// the function is not in the MIR
    NoBody(DefId),
    /// a foreign function whose symbol the host table lacks
    UnknownSymbol(Box<str>),
    /// a foreign function declared with another signature than the host's
    ForeignSignature(Box<str>),
    /// something the interpreter cannot run yet
    NotSupported(&'static str),
}

/// Runs `function`, which takes no arguments, and gives what it returns. What the program writes to its
/// standard output goes to `output`.
pub fn run(
    program: Program<'_>,
    function: DefId,
    output: &mut dyn std::io::Write,
) -> Result<Value, RunError> {
    machine::Machine::new(program, output).run(function)
}
