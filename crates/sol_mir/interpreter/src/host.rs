//! The functions that `extern "C"` blocks can reach, by symbol (pipeline plan, "The first executor is a MIR
//! interpreter"). Nothing is loaded from a library: a symbol that is not listed here is unknown.

use std::io::Write;

use vocab::InternalType;

use crate::{RunError, Value};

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
    /// the `length` bytes at an address of the program
    pub(crate) bytes: &'w dyn Fn(u64, u64) -> Result<&'w [u8], RunError>,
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

const FUNCTIONS: [HostFunction; 2] = [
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

/// C's `abs`. That of the smallest number is not defined there; here it is that number.
fn absolute(_: &mut World<'_>, arguments: &[Value]) -> Result<Value, RunError> {
    match arguments {
        [Value::Int(number)] => Ok(Value::Int(i128::from((*number as i32).wrapping_abs()))),
        _ => Err(RunError::NotSupported("`abs` of this")),
    }
}

/// POSIX `write`, for the standard output and the error stream only: how many bytes were written, or -1.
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
    let bytes = (world.bytes)(address, length)?;
    let written = match stream.write_all(bytes) {
        Ok(()) => i128::from(length),
        Err(_) => -1,
    };
    Ok(Value::Int(written))
}
