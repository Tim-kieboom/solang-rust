//! Which casts `T.(x)` between numbers lose nothing (GRAMMAR 5.15, and 5.21 for the C types).

use crate::{CType, InternalType};

/// A number type as a cast sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Numeric {
    /// an integer or a float
    Primitive(InternalType),
    C(CType),
}

impl Numeric {
    /// Whether every value of this type is one of `to`, on every target.
    pub fn converts_losslessly(self, to: Self) -> bool {
        Abi::all().all(|abi| abi.shape(self).fits_in(abi.shape(to)))
    }
}

/// What a target says about the sizes of the types. `long` is independent of the pointer, as the table of
/// GRAMMAR 5.21 has it: a `CLong` does not go into an `int`.
#[derive(Debug, Clone, Copy)]
struct Abi {
    pointer: u32,
    long: u32,
    char_signed: bool,
    wide_char_signed: bool,
}

/// The values a number type has.
#[derive(Debug, Clone, Copy)]
enum Shape {
    Signed(u32),
    Unsigned(u32),
    /// with the bits of its mantissa
    Float(u32),
    NotANumber,
}

impl Shape {
    fn fits_in(self, to: Self) -> bool {
        use Shape::*;
        match (self, to) {
            (Signed(from), Signed(to)) | (Unsigned(from), Unsigned(to)) => from <= to,
            (Unsigned(from), Signed(to)) => from < to,
            // the sign takes one of the bits
            (Signed(from), Float(to)) => from - 1 <= to,
            (Unsigned(from), Float(to)) => from <= to,
            (Float(from), Float(to)) => from <= to,
            _ => false,
        }
    }
}

impl Abi {
    fn all() -> impl Iterator<Item = Self> {
        (0..16_u32).map(|bits| Self {
            pointer: if bits & 1 == 0 { 32 } else { 64 },
            long: if bits & 2 == 0 { 32 } else { 64 },
            char_signed: bits & 4 == 0,
            // `wchar_t` is 32 bit and signed, or 16 bit and unsigned
            wide_char_signed: bits & 8 == 0,
        })
    }

    fn shape(self, numeric: Numeric) -> Shape {
        use Shape::*;
        match numeric {
            Numeric::Primitive(primitive) => {
                use InternalType as Type;
                match primitive {
                    // as an integer that holds `0x10FFFF`; what may become a `char` is not decided by size
                    Type::Char => Unsigned(21),
                    Type::I8 => Signed(8),
                    Type::I16 => Signed(16),
                    Type::I32 => Signed(32),
                    Type::I64 => Signed(64),
                    Type::I128 => Signed(128),
                    Type::Int => Signed(self.pointer),
                    Type::U8 => Unsigned(8),
                    Type::U16 => Unsigned(16),
                    Type::U32 => Unsigned(32),
                    Type::U64 => Unsigned(64),
                    Type::U128 => Unsigned(128),
                    Type::Uint => Unsigned(self.pointer),
                    Type::F32 => Float(f32::MANTISSA_DIGITS),
                    Type::F64 => Float(f64::MANTISSA_DIGITS),
                    Type::None | Type::Bool | Type::Never => NotANumber,
                }
            }
            Numeric::C(c_type) => match c_type {
                CType::Char if self.char_signed => Signed(8),
                CType::Char | CType::UnsignedChar => Unsigned(8),
                CType::SignedChar => Signed(8),
                CType::Short => Signed(16),
                CType::UnsignedShort => Unsigned(16),
                CType::Int => Signed(32),
                CType::UnsignedInt => Unsigned(32),
                CType::Long => Signed(self.long),
                CType::UnsignedLong => Unsigned(self.long),
                CType::LongLong => Signed(64),
                CType::UnsignedLongLong => Unsigned(64),
                CType::Size => Unsigned(self.pointer),
                CType::SignedSize => Signed(self.pointer),
                CType::WideChar if self.wide_char_signed => Signed(32),
                CType::WideChar => Unsigned(16),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Numeric;
    use crate::{CType, InternalType};

    const INTEGERS: [InternalType; 12] = {
        use InternalType::*;
        [U8, U16, U32, U64, U128, Uint, I8, I16, I32, I64, I128, Int]
    };

    /// The integers that `T.(x)` takes into `c_type`, and those it gives from it.
    #[track_caller]
    fn assert_row(c_type: CType, takes: &[InternalType], gives: &[InternalType]) {
        for integer in INTEGERS {
            let (primitive, c) = (Numeric::Primitive(integer), Numeric::C(c_type));
            assert_eq!(
                primitive.converts_losslessly(c),
                takes.contains(&integer),
                "{c_type:?}.({})",
                integer.as_str()
            );
            assert_eq!(
                c.converts_losslessly(primitive),
                gives.contains(&integer),
                "{}.({c_type:?})",
                integer.as_str()
            );
        }
    }

    /// The table of GRAMMAR 5.21.
    #[test]
    fn a_c_type_converts_as_the_table_says() {
        use InternalType::*;
        assert_row(CType::Char, &[], &[I16, I32, I64, I128, Int]);
        assert_row(CType::SignedChar, &[I8], &[I8, I16, I32, I64, I128, Int]);
        assert_row(
            CType::UnsignedChar,
            &[U8],
            &[U8, U16, U32, U64, U128, Uint, I16, I32, I64, I128, Int],
        );
        assert_row(CType::Short, &[I16, I8, U8], &[I16, I32, I64, I128, Int]);
        assert_row(
            CType::UnsignedShort,
            &[U16, U8],
            &[U16, U32, U64, U128, Uint, I32, I64, I128, Int],
        );
        assert_row(CType::Int, &[I32, I16, I8, U16, U8], &[I32, I64, I128, Int]);
        assert_row(
            CType::UnsignedInt,
            &[U32, U16, U8],
            &[U32, U64, U128, Uint, I64, I128],
        );
        assert_row(CType::Long, &[I32, I16, I8, U16, U8], &[I64, I128]);
        assert_row(CType::UnsignedLong, &[U32, U16, U8], &[U64, U128, I128]);
        assert_row(
            CType::LongLong,
            &[I64, I32, I16, I8, U32, U16, U8, Int],
            &[I64, I128],
        );
        assert_row(
            CType::UnsignedLongLong,
            &[U64, U32, U16, U8, Uint],
            &[U64, U128, I128],
        );
        assert_row(CType::Size, &[Uint, U32, U16, U8], &[Uint, U64, U128, I128]);
        assert_row(
            CType::SignedSize,
            &[Int, I32, I16, I8, U16, U8],
            &[Int, I64, I128],
        );
        assert_row(CType::WideChar, &[U16, U8], &[I32, I64, I128, Int]);
    }

    /// GRAMMAR 5.15
    #[test]
    fn a_primitive_converts_only_when_it_widens() {
        use InternalType::*;
        let lossless =
            |from, to| Numeric::Primitive(from).converts_losslessly(Numeric::Primitive(to));
        for (from, to) in [
            (I32, I64),
            (U8, U16),
            (U8, I16),
            (I32, Int),
            (Int, I64),
            (Uint, U64),
            (F32, F64),
            (I32, F64),
            (U16, F32),
            (Int, Int),
        ] {
            assert!(lossless(from, to), "{}.({})", to.as_str(), from.as_str());
        }
        for (from, to) in [
            (Int, U8),
            (I64, I32),
            (I8, U16),
            (U32, I32),
            (U32, Int),
            (Int, I32),
            (I32, F32),
            (I64, F64),
            (F64, F32),
            (F64, I64),
        ] {
            assert!(!lossless(from, to), "{}.({})", to.as_str(), from.as_str());
        }
    }
}
