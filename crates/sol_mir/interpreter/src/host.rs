//! The functions that `extern "C"` blocks can reach, by symbol (pipeline plan, "The first executor is a MIR
//! interpreter"). Nothing is loaded from a library: a symbol that is not listed here is unknown.

use std::io::{ErrorKind, Write};

use vocab::InternalType;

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

/// What a host function reaches outside its arguments.
pub(crate) struct World<'w> {
    pub(crate) stack: &'w [u8],
    pub(crate) statics: &'w Statics,
    pub(crate) heap: &'w mut Heap,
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

const FUNCTIONS: [HostFunction; 11] = [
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
