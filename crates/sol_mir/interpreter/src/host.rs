//! The functions that `extern "C"` blocks can reach, by symbol (pipeline plan, "The first executor is a MIR
//! interpreter"). Nothing is loaded from a library: a symbol that is not listed here is unknown.

use std::{
    collections::HashMap,
    io::{ErrorKind, Write},
    path::Path,
};

use vocab::InternalType;

mod process;
mod seed;

use crate::{
    RunError, Value,
    heap::Heap,
    machine::{Statics, bytes_at},
};

/// What a parameter of a host function holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `int` and `uint` stand for the types of the target that are as wide as a pointer
    Number(InternalType),
    /// `Ptr<u8>`, given to the function as its address
    BytePointer,
}

/// The files in memory of a run, those of each file system by its number and their paths.
pub(crate) type Files = HashMap<(u64, Vec<u8>), Vec<u8>>;

/// What a host function reaches outside its arguments.
pub(crate) struct World<'w> {
    pub(crate) stack: &'w [u8],
    pub(crate) statics: &'w Statics,
    pub(crate) heap: &'w mut Heap,
    pub(crate) files: &'w mut Files,
    /// where the standard output of the program goes
    pub(crate) output: &'w mut dyn Write,
    /// where its error stream goes
    pub(crate) errors: &'w mut dyn Write,
}

type Call = fn(&mut World<'_>, &[Value]) -> Result<Value, RunError>;

/// A function of the host and the signature it has, so that a declaration that says otherwise is not called.
pub(crate) struct HostFunction {
    symbol: &'static str,
    pub(crate) parameters: &'static [Kind],
    pub(crate) result: InternalType,
    pub(crate) call: Call,
}

const FUNCTIONS: [HostFunction; 18] = [
    HostFunction {
        symbol: "solHashSeed",
        parameters: &[],
        result: InternalType::U64,
        call: seed::hash_seed,
    },
    HostFunction {
        symbol: "solProcessRun",
        parameters: &[
            Kind::Number(InternalType::Uint),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
        ],
        result: InternalType::Uint,
        call: process::run,
    },
    HostFunction {
        symbol: "solEnvLength",
        parameters: &[
            Kind::Number(InternalType::Uint),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
        ],
        result: InternalType::Uint,
        call: variable_length,
    },
    HostFunction {
        symbol: "solEnvRead",
        parameters: &[
            Kind::Number(InternalType::Uint),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
        ],
        result: InternalType::Uint,
        call: read_variable,
    },
    HostFunction {
        symbol: "solFsWrite",
        parameters: &[
            Kind::Number(InternalType::Uint),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
        ],
        result: InternalType::I32,
        call: write_file,
    },
    HostFunction {
        symbol: "solFsLength",
        parameters: &[
            Kind::Number(InternalType::Uint),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
        ],
        result: InternalType::Uint,
        call: file_length,
    },
    HostFunction {
        symbol: "solFsRead",
        parameters: &[
            Kind::Number(InternalType::Uint),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
        ],
        result: InternalType::Uint,
        call: read_file,
    },
    HostFunction {
        symbol: "solArgument",
        parameters: &[Kind::Number(InternalType::Uint)],
        result: InternalType::Uint,
        call: argument,
    },
    HostFunction {
        symbol: "solArgumentCount",
        parameters: &[],
        result: InternalType::Uint,
        call: argument_count,
    },
    HostFunction {
        symbol: "sqrt",
        parameters: &[Kind::Number(InternalType::F64)],
        result: InternalType::F64,
        call: square_root,
    },
    HostFunction {
        symbol: "strtod",
        parameters: &[Kind::BytePointer, Kind::Number(InternalType::Uint)],
        result: InternalType::F64,
        call: read_number,
    },
    HostFunction {
        symbol: "solPanic",
        parameters: &[],
        result: InternalType::Never,
        call: panic,
    },
    HostFunction {
        symbol: "abort",
        parameters: &[],
        result: InternalType::Never,
        call: abort,
    },
    HostFunction {
        symbol: "malloc",
        parameters: &[Kind::Number(InternalType::Uint)],
        result: InternalType::Uint,
        call: allocate,
    },
    HostFunction {
        symbol: "realloc",
        parameters: &[Kind::BytePointer, Kind::Number(InternalType::Uint)],
        result: InternalType::Uint,
        call: reallocate,
    },
    HostFunction {
        symbol: "free",
        parameters: &[Kind::BytePointer],
        result: InternalType::None,
        call: free,
    },
    HostFunction {
        symbol: "abs",
        parameters: &[Kind::Number(InternalType::I32)],
        result: InternalType::I32,
        call: absolute,
    },
    HostFunction {
        symbol: "write",
        parameters: &[
            Kind::Number(InternalType::I32),
            Kind::BytePointer,
            Kind::Number(InternalType::Uint),
        ],
        result: InternalType::Int,
        call: write,
    },
];

pub(crate) fn function(symbol: &str) -> Result<&'static HostFunction, RunError> {
    FUNCTIONS
        .iter()
        .find(|function| function.symbol == symbol)
        .ok_or_else(|| RunError::UnknownSymbol(symbol.into()))
}

/// The number of the file system of the operating system; any other is one in memory.
const SYSTEM_FILES: u64 = 0;

/// Makes a text the content of a file: 0 when it is, 1 when it cannot be written.
fn write_file(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [system, path, path_length, text, text_length] = arguments else {
        return Err(RunError::NotSupported("`solFsWrite` of this"));
    };
    let (system, path) = file(world, system, path, path_length)?;
    let content = read(world, text, text_length)?;
    if system != SYSTEM_FILES {
        world.files.insert((system, path), content);
        return Ok(Value::Int(0));
    }
    let failed = std::fs::write(path_of(&path)?, content).is_err();
    Ok(Value::Int(failed.into()))
}

/// 0 for no such file, 1 for one that may not be read, otherwise the number of its bytes and 2.
fn file_length(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [system, path, path_length] = arguments else {
        return Err(RunError::NotSupported("`solFsLength` of this"));
    };
    let name = file(world, system, path, path_length)?;
    let found = match content(world, &name)? {
        Ok(content) => content.len() as u128 + 2,
        Err(ErrorKind::PermissionDenied) => 1,
        Err(_) => 0,
    };
    Ok(Value::Uint(found))
}

/// Puts the first bytes of a file at an address, as many as fit, and says how many those are.
fn read_file(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [
        system,
        path,
        path_length,
        Value::Uint(into),
        Value::Uint(capacity),
    ] = arguments
    else {
        return Err(RunError::NotSupported("`solFsRead` of this"));
    };
    let name = file(world, system, path, path_length)?;
    let Ok(mut content) = content(world, &name)? else {
        return Ok(Value::Uint(0));
    };
    content.truncate(usize::try_from(*capacity).unwrap_or(usize::MAX));
    // `std` reads into memory of the heap
    world.heap.store(address(*into)?, &content)?;
    Ok(Value::Uint(content.len() as u128))
}

/// What is in a file, or why it cannot be read.
fn content(
    world: &World<'_>,
    name: &(u64, Vec<u8>),
) -> Result<Result<Vec<u8>, ErrorKind>, RunError> {
    if name.0 != SYSTEM_FILES {
        return Ok(world.files.get(name).cloned().ok_or(ErrorKind::NotFound));
    }
    Ok(std::fs::read(path_of(&name.1)?).map_err(|error| error.kind()))
}

fn path_of(bytes: &[u8]) -> Result<&Path, RunError> {
    std::str::from_utf8(bytes)
        .map(Path::new)
        .map_err(|_| RunError::NotSupported("a path that is not UTF-8"))
}

/// What names a file: the number of its file system and its path.
fn file(
    world: &World<'_>,
    system: &Value,
    path: &Value,
    length: &Value,
) -> Result<(u64, Vec<u8>), RunError> {
    let Value::Uint(system) = system else {
        return Err(RunError::NotSupported("this file system"));
    };
    Ok((address(*system)?, read(world, path, length)?))
}

/// The bytes of the program at an address.
fn read(world: &World<'_>, at: &Value, length: &Value) -> Result<Vec<u8>, RunError> {
    let (Value::Uint(at), Value::Uint(length)) = (at, length) else {
        return Err(RunError::NotSupported("these bytes"));
    };
    let bytes = bytes_at(
        world.stack,
        world.statics,
        world.heap,
        address(*at)?,
        address(*length)?,
    )?;
    Ok(bytes.to_vec())
}

/// The number of the environment of the operating system; any other is that of a test, which is empty.
const SYSTEM_VARIABLES: u64 = 0;

/// 0 for no such variable, otherwise the number of the bytes of its value and 1.
fn variable_length(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [vars, name, name_length] = arguments else {
        return Err(RunError::NotSupported("`solEnvLength` of this"));
    };
    let found = variable(world, vars, name, name_length)?;
    Ok(Value::Uint(
        found.map_or(0, |value| value.len() as u128 + 1),
    ))
}

/// Puts the first bytes of a variable at an address, as many as fit, and says how many those are.
fn read_variable(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [
        vars,
        name,
        name_length,
        Value::Uint(into),
        Value::Uint(capacity),
    ] = arguments
    else {
        return Err(RunError::NotSupported("`solEnvRead` of this"));
    };
    let Some(mut value) = variable(world, vars, name, name_length)? else {
        return Ok(Value::Uint(0));
    };
    value.truncate(usize::try_from(*capacity).unwrap_or(usize::MAX));
    // `std` reads into memory of the heap
    world.heap.store(address(*into)?, &value)?;
    Ok(Value::Uint(value.len() as u128))
}

/// The bytes of a variable, when there is one. A name with `=` or a 0 names none.
fn variable(
    world: &World<'_>,
    vars: &Value,
    name: &Value,
    length: &Value,
) -> Result<Option<Vec<u8>>, RunError> {
    let Value::Uint(vars) = vars else {
        return Err(RunError::NotSupported("this environment"));
    };
    let name = read(world, name, length)?;
    if address(*vars)? != SYSTEM_VARIABLES || name.contains(&b'=') || name.contains(&0) {
        return Ok(None);
    }
    let Ok(name) = std::str::from_utf8(&name) else {
        return Ok(None);
    };
    Ok(std::env::var_os(name).map(std::ffi::OsString::into_encoded_bytes))
}

/// The interpreter gives the program no arguments.
fn argument_count(_: &mut World<'_>, _: &[Value]) -> Result<Value, RunError> {
    Ok(Value::Uint(0))
}

/// There is no argument to ask for, as their count is 0.
fn argument(_: &mut World<'_>, _: &[Value]) -> Result<Value, RunError> {
    Err(RunError::NotSupported("an argument of the program"))
}

/// C's `abs`. That of the smallest number is not defined there; here it is that number.
fn absolute(_: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    match arguments {
        [Value::Int(number)] => Ok(Value::Int(i128::from((*number as i32).wrapping_abs()))),
        _ => Err(RunError::NotSupported("`abs` of this")),
    }
}

/// C's `sqrt`.
fn square_root(_: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    match arguments {
        [Value::Float(number)] => Ok(Value::Float(number.sqrt())),
        _ => Err(RunError::NotSupported("`sqrt` of this")),
    }
}

/// C's `strtod` for a text that is one number as a whole, with nothing asked of where it ends.
fn read_number(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [Value::Uint(text), Value::Uint(0)] = arguments else {
        return Err(RunError::NotSupported("`strtod` of this"));
    };
    let start = address(*text)?;
    let mut written = String::new();
    loop {
        let at = start + written.len() as u64;
        let byte = bytes_at(world.stack, world.statics, world.heap, at, 1)?[0];
        if byte == 0 {
            break;
        }
        written.push(char::from(byte));
    }
    written
        .parse()
        .map(Value::Float)
        .map_err(|_| RunError::NotSupported("`strtod` of this text"))
}

/// POSIX `write`, for the standard output and the error stream only: how many bytes were written, which may be
/// less than was asked, or -1.
fn write(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [Value::Int(file), Value::Uint(address), Value::Uint(length)] = arguments else {
        return Err(RunError::NotSupported("`write` of this"));
    };
    let stream = match *file {
        1 => &mut world.output,
        2 => &mut world.errors,
        _ => {
            return Err(RunError::NotSupported(
                "writing to anything but the console",
            ));
        }
    };
    let (Ok(address), Ok(length)) = (u64::try_from(*address), u64::try_from(*length)) else {
        return Err(RunError::NotSupported("a word this wide"));
    };
    let bytes = bytes_at(world.stack, world.statics, world.heap, address, length)?;
    loop {
        return match stream.write(bytes) {
            Ok(written) => Ok(Value::Int(written as i128)),
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => Ok(Value::Int(-1)),
        };
    }
}

/// A number of the program as an address or a length.
fn address(number: u128) -> Result<u64, RunError> {
    u64::try_from(number).map_err(|_| RunError::NotSupported("a word this wide"))
}

/// C's `malloc`.
fn allocate(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [Value::Uint(length)] = arguments else {
        return Err(RunError::NotSupported("`malloc` of this"));
    };
    Ok(Value::Uint(world.heap.allocate(address(*length)?).into()))
}

/// C's `realloc`.
fn reallocate(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [Value::Uint(memory), Value::Uint(length)] = arguments else {
        return Err(RunError::NotSupported("`realloc` of this"));
    };
    let moved = world
        .heap
        .reallocate(address(*memory)?, address(*length)?)?;
    Ok(Value::Uint(moved.into()))
}

/// C's `free`.
fn free(world: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    let [Value::Uint(memory)] = arguments else {
        return Err(RunError::NotSupported("`free` of this"));
    };
    world.heap.free(address(*memory)?)?;
    Ok(Value::None)
}

/// What `panic` of `std` ends in: the machine unwinds from it.
fn panic(_: &mut World<'_>, _: &[Value]) -> Result<Value, RunError> {
    Err(RunError::Panicked)
}

/// C's `abort`.
fn abort(_: &mut World<'_>, _: &[Value]) -> Result<Value, RunError> {
    Err(RunError::Aborted)
}
