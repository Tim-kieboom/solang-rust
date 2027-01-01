//! The programs that `std.process` starts (GRAMMAR 11).

use std::{
    io::ErrorKind,
    process::{Command, ExitStatus, Output, Stdio},
};

use super::{World, address, read};
use crate::{RunError, Value};

/// The number of the backend of the operating system, the only one that starts programs.
const SYSTEM_PROCESSES: u64 = 0;

/// Runs the program that the words name, each ended by a 0, and gives a block of the heap that says what came
/// of it, as `runtime/process.c` of the backend does.
pub(super) fn run(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [Value::Uint(processes), words, length] = arguments else {
        return Err(RunError::NotSupported("`solProcessRun` of this"));
    };
    if address(*processes)? != SYSTEM_PROCESSES {
        return Err(RunError::NotSupported("a program started by a test"));
    }
    let words = read(world, words, length)?;
    let block = block(started(&words)?);
    let memory = world.heap.allocate(block.len() as u64);
    world.heap.store(memory, &block)?;
    Ok(Value::Uint(memory.into()))
}

fn started(words: &[u8]) -> Result<std::io::Result<Output>, RunError> {
    let words = std::str::from_utf8(words)
        .map_err(|_| RunError::NotSupported("an argument that is not UTF-8"))?;
    let mut words = words.split_terminator('\0');
    let program = words
        .next()
        .ok_or(RunError::NotSupported("a command without a program"))?;
    // the program does not read what the run reads, and what it writes is collected
    Ok(Command::new(program)
        .args(words)
        .stdin(Stdio::null())
        .output())
}

/// Four numbers of 8 bytes, the lowest first, that say what came of it, the exit status and the two lengths,
/// then the bytes of the standard output and of the error stream.
fn block(ran: std::io::Result<Output>) -> Vec<u8> {
    let (outcome, status, output, errors) = match ran {
        Ok(ran) => (0, status(ran.status), ran.stdout, ran.stderr),
        Err(error) => {
            let outcome = match error.kind() {
                ErrorKind::NotFound => 1,
                ErrorKind::PermissionDenied => 2,
                _ => 3,
            };
            (outcome, 0, Vec::new(), Vec::new())
        }
    };
    let header = [outcome, status, output.len() as u64, errors.len() as u64];
    let mut block: Vec<u8> = header.into_iter().flat_map(u64::to_le_bytes).collect();
    block.extend(output);
    block.extend(errors);
    block
}

/// The exit status, 128 and the signal for a program that a signal ended.
fn status(status: ExitStatus) -> u64 {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return 128 + signal as u64;
    }
    status.code().unwrap_or_default() as u64
}
