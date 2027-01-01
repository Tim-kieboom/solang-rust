//! `sol test`: runs every `#[test]` of the project in the interpreter, one after the other, and shows what a
//! failed one wrote.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use compiler::{AssertKind, Leftover, Mode, RunError, Test};
#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
use utils::span::Span;

use crate::check;
use crate::project;
use crate::report::{Failure, Report};

pub(crate) fn run(start: Option<&Path>, report: &Report) -> Result<ExitCode, Failure> {
    let project = project::load(start, report)?;
    let (mut compiler, krate) = check::compile(&project, Mode::Test, report)?;
    let tests = compiler.tests(krate);
    let mut shown = std::io::stdout().lock();
    let mut failures = Vec::new();
    for test in &tests {
        // a test writes into buffers of its own, shown when it fails
        let mut output = Vec::new();
        let mut errors = Vec::new();
        if test.unsupported {
            write_to(
                &mut shown,
                format!("test {} ... FAILED\n", test.name).as_bytes(),
            )?;
            let why = "it takes what the harness cannot hand out yet: only an `Fs` or a `System` so far\n";
            failures.push((&test.name, why.as_bytes().to_vec()));
            continue;
        }
        let Some(run) = compiler.run_test(krate, test, &mut output, &mut errors) else {
            report.compiler_faults(&compiler);
            return Err(Failure::Shown);
        };
        let why = why_failed(test, &run.ran);
        let verdict = if why.is_none() { "ok" } else { "FAILED" };
        write_to(
            &mut shown,
            format!("test {} ... {verdict}\n", test.name).as_bytes(),
        )?;
        if let Some(why) = why {
            if ended_early(&run.ran) {
                report.test_standard_faults(&compiler, &run, &mut output);
            }
            match run.panicked_at {
                // a panic is shown as a fault is, with what it wrote as its message
                Some(at) if why.is_empty() => {
                    let message = panic_message(&run.ran, &errors);
                    let panic = Panic::new_error(message, at);
                    let sources = compiler.ast_context().sources();
                    output.extend(report.shown(&panic, sources).into_bytes());
                }
                _ => {
                    output.append(&mut errors);
                    if !why.is_empty() {
                        output.extend(format!("{why}\n").into_bytes());
                    }
                }
            }
            failures.push((&test.name, output));
        }
    }
    if !failures.is_empty() {
        write_to(&mut shown, b"\nfailures:\n")?;
        for (name, output) in &failures {
            write_to(&mut shown, format!("\n---- {name} ----\n").as_bytes())?;
            write_to(&mut shown, output)?;
        }
        write_to(&mut shown, b"\nfailures:\n")?;
        for (name, _) in &failures {
            write_to(&mut shown, format!("    {name}\n").as_bytes())?;
        }
        write_to(&mut shown, b"\n")?;
    }
    let failed = failures.len();
    let passed = tests.len() - failed;
    write_to(
        &mut shown,
        format!("{passed} passed, {failed} failed\n").as_bytes(),
    )?;
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// What a panic said: a failed check of the language writes nothing itself.
fn panic_message(ran: &Result<Leftover, RunError>, errors: &[u8]) -> String {
    let check = match ran {
        Err(RunError::Panic(AssertKind::Overflow)) => "arithmetic overflow",
        Err(RunError::Panic(AssertKind::DivideByZero)) => "division by zero",
        Err(RunError::Panic(AssertKind::ShiftOverflow)) => "shift overflow",
        _ => "",
    };
    let written = String::from_utf8_lossy(errors);
    format!("{written}{check}").trim_end().to_string()
}

/// A panic in a test, in the shape of a fault so that it is shown as one.
struct Panic {
    message: String,
    span: Span,
    mode: FaultMode,
    details: Details,
    #[cfg(debug_assertions)]
    backtrace: Backtrace,
}

impl Faultable<String> for Panic {
    fn kind(&self) -> &String {
        &self.message
    }

    fn span(&self) -> &Span {
        &self.span
    }

    fn mode(&self) -> &FaultMode {
        &self.mode
    }

    fn name(&self) -> &'static str {
        "Panic"
    }

    fn details(&self) -> &Details {
        &self.details
    }

    fn details_mut(&mut self) -> &mut Details {
        &mut self.details
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    fn new_fault(message: String, span: Span, mode: FaultMode) -> Self {
        Self {
            message,
            span,
            mode,
            details: Details::default(),
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}

/// Whether the run stopped at something the compiler could not do, not at something the program did.
fn ended_early(ran: &Result<Leftover, RunError>) -> bool {
    use RunError::{Aborted, MainFailed, Panic, Panicked};
    matches!(ran, Err(error) if !matches!(error, Aborted | MainFailed | Panic(_) | Panicked))
}

/// Why `test` failed, or `None` when it passed. A panic says why itself, on the error stream.
fn why_failed(test: &Test, ran: &Result<Leftover, RunError>) -> Option<String> {
    let panicked = matches!(ran, Err(RunError::Panic(_) | RunError::Panicked));
    match ran {
        _ if panicked && test.expects_panic => None,
        _ if panicked => Some(String::new()),
        Ok(_) if test.expects_panic => Some("it was expected to panic".into()),
        Ok(_) => None,
        Err(error) => Some(format!("the run ended early: {error:?}")),
    }
}

fn write_to(into: &mut impl Write, bytes: &[u8]) -> Result<(), Failure> {
    into.write_all(bytes)
        .map_err(|error| Failure::Message(format!("cannot write: {error}")))
}
