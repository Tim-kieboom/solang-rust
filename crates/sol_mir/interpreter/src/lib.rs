//! The interpreter: runs MIR on byte-addressed memory with the layouts of the target (pipeline plan, "The first
//! executor is a MIR interpreter").

mod heap;
mod host;
mod machine;
mod operator;

use std::collections::HashSet;

use collect::DefId;
use layout::CrateLayouts;
use mir::AssertKind;
use utils::span::Span;
use vocab::Target;

/// What is run: a monomorphized program.
#[derive(Debug, Clone, Copy)]
pub struct Program<'a> {
    pub program: &'a mono::Program,
    /// the layouts of its types
    pub layouts: &'a CrateLayouts,
    pub target: Target,
    /// how many blocks may run before the run is ended, so that an endless loop ends
    pub step_limit: u64,
    /// for each parameter of the entry the number of the backend of each of its words; 0, the operating system,
    /// where none is said
    pub backends: &'a [Vec<u64>],
}

/// A limit that a program which ends does not come near.
pub const STEP_LIMIT: u64 = 100_000_000;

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

/// A run that came to its end.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    /// what the entry returned
    pub value: Value,
    pub leftover: Leftover,
    /// how many blocks ran
    pub steps: u64,
}

/// The heap memory that is still allocated when a run ends: what was leaked, by `forget` or by `malloc` without
/// `free`. A run that ends early says nothing of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Leftover {
    pub allocations: usize,
    pub bytes: u64,
}

/// Why a run ended early.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// a failed check (GRAMMAR 5.15)
    Panic(AssertKind),
    /// `panic` was called (GRAMMAR 5.30)
    Panicked,
    /// a panic in a `drop` that ran because of a panic
    PanicInPanic,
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
    /// memory of the heap is used after `free` or `realloc` gave it back
    UseAfterFree,
    /// an access outside every allocation, the null pointer too
    OutOfBounds,
    /// `free` or `realloc` of what is not the start of a live allocation
    BadFree,
    /// the program called C's `abort`
    Aborted,
    /// something the interpreter cannot run yet
    NotSupported(&'static str),
    /// `main` returned an `Err`, which was printed (GRAMMAR 5.19)
    MainFailed,
    /// a constant is read while its value is being worked out
    ConstCycle,
}

/// What a compile-time evaluation is held to (GRAMMAR 5.29).
#[derive(Debug, Clone, Copy)]
pub struct ConstLimits<'a> {
    /// the constants, none of which may need itself
    pub constants: &'a HashSet<DefId>,
    /// the calls that may be open at once
    pub depth: usize,
}

/// Why a compile-time evaluation gave no value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstError {
    pub error: RunError,
    /// the functions that were being run, the one that was asked for first; constants are functions too
    pub calls: Vec<DefId>,
}

/// Works out the constant that is the entry of `program`. The value of one with parts is [`Value::None`]: it
/// was worked out without a fault, and is not given. What a panic writes goes to `errors`.
pub fn evaluate(
    program: Program<'_>,
    limits: ConstLimits<'_>,
    errors: &mut dyn std::io::Write,
) -> Result<Value, ConstError> {
    let mut output = std::io::sink();
    machine::Machine::new(program, &mut output, errors).evaluate(limits)
}

/// [`run`], and when it ended in a panic what each open call was at where that started, the innermost first.
pub fn run_traced(
    program: Program<'_>,
    output: &mut dyn std::io::Write,
    errors: &mut dyn std::io::Write,
) -> (Result<Finished, RunError>, Vec<Span>) {
    machine::Machine::new(program, output, errors).run_traced()
}

/// Runs the entry of the program, a function that takes no arguments, and gives what it returns and what it
/// leaves allocated. What the program writes to its standard output goes to `output`, and to its error stream to `errors`.
pub fn run(
    program: Program<'_>,
    output: &mut dyn std::io::Write,
    errors: &mut dyn std::io::Write,
) -> Result<Finished, RunError> {
    machine::Machine::new(program, output, errors).run()
}
