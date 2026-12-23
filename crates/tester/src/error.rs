use compiler::CompileFault;

/// The tester has no fault type of its own: what it adds to the faults of the compiler (a file it cannot write) is a
/// driver fault.
pub type CompileResult<T = ()> = Result<T, CompileFault>;
