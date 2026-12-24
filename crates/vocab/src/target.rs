//! The machine that code is compiled for (pipeline plan, "`Target`"): a parameter of typeck, layout, const
//! evaluation and the interpreter.

use crate::InternalType;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Target {
    pub pointer_width: PointerWidth,
    pub endianness: Endianness,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PointerWidth {
    Bits32,
    #[default]
    Bits64,
}

impl Target {
    /// The integer type of a fixed width that `primitive` is on this target: `int` and `uint` are as wide as a
    /// pointer (GRAMMAR 5.33), every other type is itself.
    pub fn fixed_width(self, primitive: InternalType) -> InternalType {
        use InternalType::{I32, I64, Int, U32, U64, Uint};
        match (primitive, self.pointer_width) {
            (Int, PointerWidth::Bits32) => I32,
            (Int, PointerWidth::Bits64) => I64,
            (Uint, PointerWidth::Bits32) => U32,
            (Uint, PointerWidth::Bits64) => U64,
            (other, _) => other,
        }
    }
}

/// There is no big-endian target yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Endianness {
    #[default]
    Little,
}
