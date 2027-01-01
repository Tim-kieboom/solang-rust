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

    impl OverflowingAdd {
        const overflowingAdd(this, right int) Overflowing<int> {
            wide := i128.(this) + i128.(right)
            classified(int.lossy(wide), wide < i128.(int.MIN), wide > i128.(int.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right int) Overflowing<int> {
            wide := i128.(this) - i128.(right)
            classified(int.lossy(wide), wide < i128.(int.MIN), wide > i128.(int.MAX))
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right int) Overflowing<int> {
            wide := i128.(this) * i128.(right)
            classified(int.lossy(wide), wide < i128.(int.MIN), wide > i128.(int.MAX))
        }
    }
}

i8::{
    /// The bytes of the number, the lowest first.
    pub const toLeBytes(this) [1]u8 => [u8.lossy(this)]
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

    impl OverflowingAdd {
        const overflowingAdd(this, right i8) Overflowing<i8> {
            wide := i128.(this) + i128.(right)
            classified(i8.lossy(wide), wide < i128.(i8.MIN), wide > i128.(i8.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right i8) Overflowing<i8> {
            wide := i128.(this) - i128.(right)
            classified(i8.lossy(wide), wide < i128.(i8.MIN), wide > i128.(i8.MAX))
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right i8) Overflowing<i8> {
            wide := i128.(this) * i128.(right)
            classified(i8.lossy(wide), wide < i128.(i8.MIN), wide > i128.(i8.MAX))
        }
    }
}

i16::{
    /// The bytes of the number, the lowest first.
    pub const toLeBytes(this) [2]u8 => [u8.lossy(this), u8.lossy(this >> 8)]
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

    impl OverflowingAdd {
        const overflowingAdd(this, right i16) Overflowing<i16> {
            wide := i128.(this) + i128.(right)
            classified(i16.lossy(wide), wide < i128.(i16.MIN), wide > i128.(i16.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right i16) Overflowing<i16> {
            wide := i128.(this) - i128.(right)
            classified(i16.lossy(wide), wide < i128.(i16.MIN), wide > i128.(i16.MAX))
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right i16) Overflowing<i16> {
            wide := i128.(this) * i128.(right)
            classified(i16.lossy(wide), wide < i128.(i16.MIN), wide > i128.(i16.MAX))
        }
    }
}

i32::{
    /// The bytes of the number, the lowest first.
    pub const toLeBytes(this) [4]u8 => [u8.lossy(this), u8.lossy(this >> 8), u8.lossy(this >> 16), u8.lossy(this >> 24)]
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

    impl OverflowingAdd {
        const overflowingAdd(this, right i32) Overflowing<i32> {
            wide := i128.(this) + i128.(right)
            classified(i32.lossy(wide), wide < i128.(i32.MIN), wide > i128.(i32.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right i32) Overflowing<i32> {
            wide := i128.(this) - i128.(right)
            classified(i32.lossy(wide), wide < i128.(i32.MIN), wide > i128.(i32.MAX))
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right i32) Overflowing<i32> {
            wide := i128.(this) * i128.(right)
            classified(i32.lossy(wide), wide < i128.(i32.MIN), wide > i128.(i32.MAX))
        }
    }
}

i64::{
    /// The bytes of the number, the lowest first.
    pub const toLeBytes(this) [8]u8 => [u8.lossy(this), u8.lossy(this >> 8), u8.lossy(this >> 16), u8.lossy(this >> 24), u8.lossy(this >> 32), u8.lossy(this >> 40), u8.lossy(this >> 48), u8.lossy(this >> 56)]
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

    impl OverflowingAdd {
        const overflowingAdd(this, right i64) Overflowing<i64> {
            wide := i128.(this) + i128.(right)
            classified(i64.lossy(wide), wide < i128.(i64.MIN), wide > i128.(i64.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right i64) Overflowing<i64> {
            wide := i128.(this) - i128.(right)
            classified(i64.lossy(wide), wide < i128.(i64.MIN), wide > i128.(i64.MAX))
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right i64) Overflowing<i64> {
            wide := i128.(this) * i128.(right)
            classified(i64.lossy(wide), wide < i128.(i64.MIN), wide > i128.(i64.MAX))
        }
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

    impl OverflowingAdd {
        const overflowingAdd(this, right uint) Overflowing<uint> {
            wide := u128.(this) + u128.(right)
            classified(uint.lossy(wide), false, wide > u128.(uint.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right uint) Overflowing<uint> {
            wide := i128.(this) - i128.(right)
            classified(uint.lossy(wide), wide < 0, false)
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right uint) Overflowing<uint> {
            wide := u128.(this) * u128.(right)
            classified(uint.lossy(wide), false, wide > u128.(uint.MAX))
        }
    }
}

u8::{
    /// The bytes of the number, the lowest first.
    pub const toLeBytes(this) [1]u8 => [u8.lossy(this)]
    pub min(this, other u8) u8 => if other < this { other } else { this }
    pub max(this, other u8) u8 => if other > this { other } else { this }

    impl MaxValue {
        const MAX u8 => !0
    }

    impl MinValue {
        const MIN u8 => 0
    }

    impl OverflowingAdd {
        const overflowingAdd(this, right u8) Overflowing<u8> {
            wide := u128.(this) + u128.(right)
            classified(u8.lossy(wide), false, wide > u128.(u8.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right u8) Overflowing<u8> {
            wide := i128.(this) - i128.(right)
            classified(u8.lossy(wide), wide < 0, false)
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right u8) Overflowing<u8> {
            wide := u128.(this) * u128.(right)
            classified(u8.lossy(wide), false, wide > u128.(u8.MAX))
        }
    }
}

u16::{
    /// The bytes of the number, the lowest first.
    pub const toLeBytes(this) [2]u8 => [u8.lossy(this), u8.lossy(this >> 8)]
    pub min(this, other u16) u16 => if other < this { other } else { this }
    pub max(this, other u16) u16 => if other > this { other } else { this }

    impl MaxValue {
        const MAX u16 => !0
    }

    impl MinValue {
        const MIN u16 => 0
    }

    impl OverflowingAdd {
        const overflowingAdd(this, right u16) Overflowing<u16> {
            wide := u128.(this) + u128.(right)
            classified(u16.lossy(wide), false, wide > u128.(u16.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right u16) Overflowing<u16> {
            wide := i128.(this) - i128.(right)
            classified(u16.lossy(wide), wide < 0, false)
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right u16) Overflowing<u16> {
            wide := u128.(this) * u128.(right)
            classified(u16.lossy(wide), false, wide > u128.(u16.MAX))
        }
    }
}

u32::{
    /// The bytes of the number, the lowest first.
    pub const toLeBytes(this) [4]u8 => [u8.lossy(this), u8.lossy(this >> 8), u8.lossy(this >> 16), u8.lossy(this >> 24)]
    pub min(this, other u32) u32 => if other < this { other } else { this }
    pub max(this, other u32) u32 => if other > this { other } else { this }

    impl MaxValue {
        const MAX u32 => !0
    }

    impl MinValue {
        const MIN u32 => 0
    }

    impl OverflowingAdd {
        const overflowingAdd(this, right u32) Overflowing<u32> {
            wide := u128.(this) + u128.(right)
            classified(u32.lossy(wide), false, wide > u128.(u32.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right u32) Overflowing<u32> {
            wide := i128.(this) - i128.(right)
            classified(u32.lossy(wide), wide < 0, false)
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right u32) Overflowing<u32> {
            wide := u128.(this) * u128.(right)
            classified(u32.lossy(wide), false, wide > u128.(u32.MAX))
        }
    }
}

u64::{
    /// The bytes of the number, the lowest first.
    pub const toLeBytes(this) [8]u8 => [u8.lossy(this), u8.lossy(this >> 8), u8.lossy(this >> 16), u8.lossy(this >> 24), u8.lossy(this >> 32), u8.lossy(this >> 40), u8.lossy(this >> 48), u8.lossy(this >> 56)]
    pub min(this, other u64) u64 => if other < this { other } else { this }
    pub max(this, other u64) u64 => if other > this { other } else { this }

    impl MaxValue {
        const MAX u64 => !0
    }

    impl MinValue {
        const MIN u64 => 0
    }

    impl OverflowingAdd {
        const overflowingAdd(this, right u64) Overflowing<u64> {
            wide := u128.(this) + u128.(right)
            classified(u64.lossy(wide), false, wide > u128.(u64.MAX))
        }
    }

    impl OverflowingSub {
        const overflowingSub(this, right u64) Overflowing<u64> {
            wide := i128.(this) - i128.(right)
            classified(u64.lossy(wide), wide < 0, false)
        }
    }

    impl OverflowingMul {
        const overflowingMul(this, right u64) Overflowing<u64> {
            wide := u128.(this) * u128.(right)
            classified(u64.lossy(wide), false, wide > u128.(u64.MAX))
        }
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
