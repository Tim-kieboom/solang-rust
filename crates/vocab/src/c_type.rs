//! The C types of `std.ffi` whose size or sign depends on the target (GRAMMAR 5.21, O149). `std` declares them
//! and the compiler says what they hold, as it does for `int` and `uint`.

use crate::{InternalType, PointerWidth, Target};

/// Every C type but `CVoid`, which has no values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CType {
    Char,
    SignedChar,
    UnsignedChar,
    Short,
    UnsignedShort,
    Int,
    UnsignedInt,
    Long,
    UnsignedLong,
    LongLong,
    UnsignedLongLong,
    Size,
    SignedSize,
    WideChar,
}

impl CType {
    pub const ALL: [Self; 14] = [
        Self::Char,
        Self::SignedChar,
        Self::UnsignedChar,
        Self::Short,
        Self::UnsignedShort,
        Self::Int,
        Self::UnsignedInt,
        Self::Long,
        Self::UnsignedLong,
        Self::LongLong,
        Self::UnsignedLongLong,
        Self::Size,
        Self::SignedSize,
        Self::WideChar,
    ];

    /// What `std.ffi` calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Char => "CChar",
            Self::SignedChar => "CSChar",
            Self::UnsignedChar => "CUChar",
            Self::Short => "CShort",
            Self::UnsignedShort => "CUShort",
            Self::Int => "CInt",
            Self::UnsignedInt => "CUInt",
            Self::Long => "CLong",
            Self::UnsignedLong => "CULong",
            Self::LongLong => "CLongLong",
            Self::UnsignedLongLong => "CULongLong",
            Self::Size => "CSize",
            Self::SignedSize => "CSSize",
            Self::WideChar => "CWChar",
        }
    }

    /// The primitive with its bytes on `target`. A [`Target`] has no operating system yet, so `char`, `long`
    /// and `wchar_t` are those of Linux on x86.
    pub fn primitive(self, target: Target) -> InternalType {
        use InternalType::*;
        match self {
            Self::Char | Self::SignedChar => I8,
            Self::UnsignedChar => U8,
            Self::Short => I16,
            Self::UnsignedShort => U16,
            Self::Int | Self::WideChar => I32,
            Self::UnsignedInt => U32,
            Self::Long => match target.pointer_width {
                PointerWidth::Bits32 => I32,
                PointerWidth::Bits64 => I64,
            },
            Self::UnsignedLong => match target.pointer_width {
                PointerWidth::Bits32 => U32,
                PointerWidth::Bits64 => U64,
            },
            Self::LongLong => I64,
            Self::UnsignedLongLong => U64,
            Self::Size => target.fixed_width(Uint),
            Self::SignedSize => target.fixed_width(Int),
        }
    }

    /// The smallest and largest number a literal of this type may be: one that fits it on every target
    /// (GRAMMAR 5.21).
    pub fn literal_range(self) -> (i128, u128) {
        let signed = |low: i32, high: i32| (i128::from(low), u128::from(high.unsigned_abs()));
        match self {
            // signed or not, by target
            Self::Char => (0, 127),
            Self::SignedChar => signed(i8::MIN.into(), i8::MAX.into()),
            Self::UnsignedChar => (0, u8::MAX.into()),
            Self::Short => signed(i16::MIN.into(), i16::MAX.into()),
            Self::UnsignedShort => (0, u16::MAX.into()),
            Self::Int | Self::Long | Self::SignedSize => signed(i32::MIN, i32::MAX),
            Self::UnsignedInt | Self::UnsignedLong | Self::Size => (0, u32::MAX.into()),
            Self::LongLong => (i64::MIN.into(), i64::MAX.unsigned_abs().into()),
            Self::UnsignedLongLong => (0, u64::MAX.into()),
            // 16 bit unsigned on Windows, 32 bit signed elsewhere
            Self::WideChar => (0, u16::MAX.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CType;
    use crate::{InternalType, PointerWidth, Target};

    fn on(pointer_width: PointerWidth, c_type: CType) -> InternalType {
        c_type.primitive(Target {
            pointer_width,
            ..Target::default()
        })
    }

    /// The sizes of the table of GRAMMAR 5.21.
    #[test]
    fn a_long_and_a_size_depend_on_the_target() {
        use InternalType::{I16, I32, I64, U32, U64};
        for (c_type, on_32, on_64) in [
            (CType::Short, I16, I16),
            (CType::Int, I32, I32),
            (CType::Long, I32, I64),
            (CType::UnsignedLong, U32, U64),
            (CType::LongLong, I64, I64),
            (CType::Size, U32, U64),
            (CType::SignedSize, I32, I64),
        ] {
            assert_eq!(on(PointerWidth::Bits32, c_type), on_32, "{c_type:?}");
            assert_eq!(on(PointerWidth::Bits64, c_type), on_64, "{c_type:?}");
        }
    }
}
