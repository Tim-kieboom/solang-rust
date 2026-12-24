//! The functions that `extern "C"` blocks can reach, by symbol (pipeline plan, "The first executor is a MIR
//! interpreter"). Nothing is loaded from a library: a symbol that is not listed here is unknown.

use vocab::InternalType;

use crate::{RunError, Value};

/// A function of the host and the signature it has, so that a declaration that says otherwise is not called.
pub(crate) struct HostFunction {
    symbol: &'static str,
    pub(crate) parameters: &'static [InternalType],
    pub(crate) result: InternalType,
    pub(crate) call: fn(&[Value]) -> Result<Value, RunError>,
}

const FUNCTIONS: [HostFunction; 1] = [HostFunction {
    symbol: "abs",
    parameters: &[InternalType::I32],
    result: InternalType::I32,
    call: absolute,
}];

pub(crate) fn function(symbol: &str) -> Result<&'static HostFunction, RunError> {
    FUNCTIONS
        .iter()
        .find(|function| function.symbol == symbol)
        .ok_or_else(|| RunError::UnknownSymbol(symbol.into()))
}

/// C's `abs`. That of the smallest number is not defined there; here it is that number.
fn absolute(arguments: &[Value]) -> Result<Value, RunError> {
    match arguments {
        [Value::Int(number)] => Ok(Value::Int(i128::from((*number as i32).wrapping_abs()))),
        _ => Err(RunError::NotSupported("`abs` of this")),
    }
}
