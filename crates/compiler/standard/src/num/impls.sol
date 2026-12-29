// The methods of the numbers (docs/PRELUDE.md 4) and their `MaxValue` and `MinValue`. `pow`, `root`, `sqrt`,
// `floor` and `ceil` come when a mock needs them.

/// The square root of C.
extern "C" (
    sqrt(number f64) f64
)

int::{
    pub abs(this) int => if this < 0 { -this } else { this }
    /// `abs` without the overflow of the smallest number, which has no positive one of its own type.
    pub unsignedAbs(this) uint => if this < 0 { uint.lossy(-(this + 1)) + 1 } else { uint.lossy(this) }
    pub min(this, other int) int => if other < this { other } else { this }
    pub max(this, other int) int => if other > this { other } else { this }

    // as wide as a pointer of the target: the lowest value is the sign bit, which is shifted to
    impl MaxValue {
        const MAX int => {
            mut bit := 1
            for bit > 0 {
                bit = bit << 1
            }
            !bit
        }
    }

    impl MinValue {
        const MIN int => {
            mut bit := 1
            for bit > 0 {
                bit = bit << 1
            }
            bit
        }
    }
}

i8::{
    pub abs(this) i8 => if this < 0 { -this } else { this }
    pub unsignedAbs(this) u8 => if this < 0 { u8.lossy(-(this + 1)) + 1 } else { u8.lossy(this) }
    pub min(this, other i8) i8 => if other < this { other } else { this }
    pub max(this, other i8) i8 => if other > this { other } else { this }

    impl MaxValue {
        const MAX i8 => 127
    }

    impl MinValue {
        const MIN i8 => -128
    }
}

i16::{
    pub abs(this) i16 => if this < 0 { -this } else { this }
    pub unsignedAbs(this) u16 => if this < 0 { u16.lossy(-(this + 1)) + 1 } else { u16.lossy(this) }
    pub min(this, other i16) i16 => if other < this { other } else { this }
    pub max(this, other i16) i16 => if other > this { other } else { this }

    impl MaxValue {
        const MAX i16 => 32767
    }

    impl MinValue {
        const MIN i16 => -32768
    }
}

i32::{
    pub abs(this) i32 => if this < 0 { -this } else { this }
    pub unsignedAbs(this) u32 => if this < 0 { u32.lossy(-(this + 1)) + 1 } else { u32.lossy(this) }
    pub min(this, other i32) i32 => if other < this { other } else { this }
    pub max(this, other i32) i32 => if other > this { other } else { this }

    impl MaxValue {
        const MAX i32 => 2147483647
    }

    impl MinValue {
        const MIN i32 => -2147483648
    }
}

i64::{
    pub abs(this) i64 => if this < 0 { -this } else { this }
    pub unsignedAbs(this) u64 => if this < 0 { u64.lossy(-(this + 1)) + 1 } else { u64.lossy(this) }
    pub min(this, other i64) i64 => if other < this { other } else { this }
    pub max(this, other i64) i64 => if other > this { other } else { this }

    impl MaxValue {
        const MAX i64 => 9223372036854775807
    }

    impl MinValue {
        const MIN i64 => -9223372036854775808
    }
}

i128::{
    pub abs(this) i128 => if this < 0 { -this } else { this }
    pub unsignedAbs(this) u128 => if this < 0 { u128.lossy(-(this + 1)) + 1 } else { u128.lossy(this) }
    pub min(this, other i128) i128 => if other < this { other } else { this }
    pub max(this, other i128) i128 => if other > this { other } else { this }

    impl MaxValue {
        const MAX i128 => 170141183460469231731687303715884105727
    }

    impl MinValue {
        const MIN i128 => !170141183460469231731687303715884105727
    }
}

uint::{
    pub min(this, other uint) uint => if other < this { other } else { this }
    pub max(this, other uint) uint => if other > this { other } else { this }

    impl MaxValue {
        const MAX uint => !0
    }

    impl MinValue {
        const MIN uint => 0
    }
}

u8::{
    pub min(this, other u8) u8 => if other < this { other } else { this }
    pub max(this, other u8) u8 => if other > this { other } else { this }

    impl MaxValue {
        const MAX u8 => !0
    }

    impl MinValue {
        const MIN u8 => 0
    }
}

u16::{
    pub min(this, other u16) u16 => if other < this { other } else { this }
    pub max(this, other u16) u16 => if other > this { other } else { this }

    impl MaxValue {
        const MAX u16 => !0
    }

    impl MinValue {
        const MIN u16 => 0
    }
}

u32::{
    pub min(this, other u32) u32 => if other < this { other } else { this }
    pub max(this, other u32) u32 => if other > this { other } else { this }

    impl MaxValue {
        const MAX u32 => !0
    }

    impl MinValue {
        const MIN u32 => 0
    }
}

u64::{
    pub min(this, other u64) u64 => if other < this { other } else { this }
    pub max(this, other u64) u64 => if other > this { other } else { this }

    impl MaxValue {
        const MAX u64 => !0
    }

    impl MinValue {
        const MIN u64 => 0
    }
}

u128::{
    pub min(this, other u128) u128 => if other < this { other } else { this }
    pub max(this, other u128) u128 => if other > this { other } else { this }

    impl MaxValue {
        const MAX u128 => !0
    }

    impl MinValue {
        const MIN u128 => 0
    }
}

f32::{
    /// Zero stays positive zero and `NaN` stays `NaN`.
    pub abs(this) f32 => if this <= 0.0 { 0.0 - this } else { this }
    /// The other one when one of the two is `NaN`.
    pub min(this, other f32) f32 => if other < this || this != this { other } else { this }
    pub max(this, other f32) f32 => if other > this || this != this { other } else { this }

    impl MaxValue {
        const MAX f32 => 3.4028235e38
    }

    impl MinValue {
        const MIN f32 => -3.4028235e38
    }
}

f64::{
    pub const PI f64 => 3.14159265358979323846

    /// Zero stays positive zero and `NaN` stays `NaN`.
    pub abs(this) f64 => if this <= 0.0 { 0.0 - this } else { this }
    /// The other one when one of the two is `NaN`.
    pub min(this, other f64) f64 => if other < this || this != this { other } else { this }
    pub max(this, other f64) f64 => if other > this || this != this { other } else { this }

    pub sqrt(this) f64 => sqrt(this)

    impl MaxValue {
        const MAX f64 => 1.7976931348623157e308
    }

    impl MinValue {
        const MIN f64 => -1.7976931348623157e308
    }
}

char::{
    impl MaxValue {
        const MAX char => '\u{10FFFF}'
    }

    impl MinValue {
        const MIN char => '\0'
    }
}
