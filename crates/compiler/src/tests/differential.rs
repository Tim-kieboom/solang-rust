//! Differential tests (slice 5): every program that a test runs on the interpreter is also built as an
//! executable, which has to write the same and end the same way. Without the `llvm` feature only the
//! interpreter runs.

use ast::CrateId;
use interpreter::{Leftover, RunError};

use crate::Compiler;

/// [`Compiler::run_main`], whose executable does the same.
#[track_caller]
pub(super) fn run_main(
    compiler: &Compiler,
    krate: CrateId,
    output: &mut Vec<u8>,
    errors: &mut Vec<u8>,
) -> Option<Result<Leftover, RunError>> {
    let result = compiler.run_main(krate, output, errors);
    #[cfg(feature = "llvm")]
    if let (Some(result), Some(data)) = (&result, compiler.crate_data(krate))
        && let Some(concrete) = data.concrete.as_ref()
    {
        let program = llvm::Program {
            program: &concrete.program,
            layouts: &concrete.layouts,
            crates: compiler.crates(),
            target: compiler.target,
            show_result: false,
        };
        let ended = result.as_ref().map(|_| ());
        native::same(program, ended.map_err(Clone::clone), output, errors);
    }
    result
}

#[cfg(feature = "llvm")]
pub(super) mod native {
    use std::os::unix::process::ExitStatusExt;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use interpreter::{RunError, Value};
    use llvm::Optimization;
    use mir::AssertKind;
    use vocab::PointerWidth;

    /// A directory of its own for each executable.
    pub(in crate::tests) fn directory() -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sol-llvm-{}-{number}", std::process::id());
        let directory = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&directory).expect("a temporary directory");
        directory
    }

    /// What a run writes to standard output and to the error stream, and the status it ends with.
    #[derive(Debug, PartialEq, Eq)]
    pub(in crate::tests) struct Run {
        pub output: String,
        pub errors: String,
        pub status: Option<i32>,
    }

    impl Run {
        pub(in crate::tests) fn new(output: &[u8], errors: &[u8], status: Option<i32>) -> Self {
            Self {
                output: String::from_utf8_lossy(output).into_owned(),
                errors: String::from_utf8_lossy(errors).into_owned(),
                status,
            }
        }
    }

    /// Builds the executable of `program` and runs it. Without the optimization of LLVM it does the same.
    #[track_caller]
    pub(in crate::tests) fn build_and_run(program: llvm::Program<'_>) -> Run {
        let plain = build_and_run_with(program, Optimization::None);
        let optimized = build_and_run_with(program, Optimization::Full);
        assert_eq!(optimized, plain, "optimized");
        optimized
    }

    #[track_caller]
    fn build_and_run_with(program: llvm::Program<'_>, optimization: Optimization) -> Run {
        let directory = directory();
        let object = directory.join("program.o");
        let executable = directory.join("program");
        if let Err(error) = llvm::compile(program, optimization, &object) {
            panic!("{error}");
        }
        let linked = Command::new("cc")
            .arg(&object)
            .args(crate::executable::write_runtime(&object).expect("written"))
            .arg("-o")
            .arg(&executable)
            .arg("-lm")
            .status()
            .expect("`cc` runs");
        assert!(linked.success(), "linking failed");
        let run = Command::new(&executable)
            .output()
            .expect("the executable runs");
        let _ = std::fs::remove_dir_all(&directory);
        // a process that a signal ends has the status a shell gives it, 134 for `abort`
        let status = run.status.code();
        let status = status.or_else(|| run.status.signal().map(|signal| 128 + signal));
        Run::new(&run.stdout, &run.stderr, status)
    }

    /// The executable of `program` writes what the interpreter wrote and ends as its run did.
    ///
    /// A run that the interpreter gave up on says nothing about the program, and the backend is only for
    /// 64-bit targets.
    #[track_caller]
    pub(in crate::tests) fn same(
        program: llvm::Program<'_>,
        ended: Result<(), RunError>,
        output: &[u8],
        errors: &[u8],
    ) {
        if program.target.pointer_width != PointerWidth::Bits64 {
            return;
        }
        // only the executable says which check failed
        let (status, message) = match ended {
            Ok(()) => (0, ""),
            Err(RunError::MainFailed) => (1, ""),
            Err(RunError::Panicked) => (101, ""),
            Err(RunError::Panic(kind)) => (101, message(kind)),
            Err(RunError::PanicInPanic) => (134, ""),
            Err(_) => return,
        };
        let ran = build_and_run(program);
        let mut expected = Run::new(output, errors, Some(status));
        if status == 134 {
            // and then what the second panic says
            assert!(ran.errors.starts_with(&expected.errors), "{ran:?}");
            expected.errors.clone_from(&ran.errors);
        } else {
            expected.errors.push_str(message);
        }
        assert_eq!(ran, expected, "compiled");
    }

    /// The bytes of what the interpreter says `f` returned, as the executable has them.
    pub(in crate::tests) fn bytes(value: &Value, program: &llvm::Program<'_>) -> Vec<u8> {
        let size = program
            .program
            .body(program.program.entry())
            .map(|body| body.local(body.return_local()).r#type)
            .and_then(|r#type| program.layouts.of(r#type))
            .map_or(0, |layout| layout.size as usize);
        let bytes = match value {
            Value::None => return Vec::new(),
            Value::Str(text) => return text.as_bytes().to_vec(),
            Value::Bool(value) => u128::from(*value),
            Value::Char(value) => u128::from(u32::from(*value)),
            Value::Int(value) => *value as u128,
            Value::Uint(value) => *value,
            Value::Float(value) if size == 4 => u128::from((*value as f32).to_bits()),
            Value::Float(value) => u128::from(value.to_bits()),
        };
        bytes.to_le_bytes()[..size].to_vec()
    }

    fn message(kind: AssertKind) -> &'static str {
        match kind {
            AssertKind::Overflow => "panic: arithmetic overflow\n",
            AssertKind::DivideByZero => "panic: division by zero\n",
            AssertKind::ShiftOverflow => "panic: shift overflow\n",
        }
    }
}
