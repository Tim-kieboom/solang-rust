// std.num (docs/PRELUDE.md 4): the methods of the numbers. `pow`, `root`, `sqrt`, `floor` and `ceil` come when a mock
// needs them.

int::{
    pub abs(this) int => if this < 0 { -this } else { this }
    pub min(this, other int) int => if other < this { other } else { this }
    pub max(this, other int) int => if other > this { other } else { this }
}

i8::{
    pub abs(this) i8 => if this < 0 { -this } else { this }
    pub min(this, other i8) i8 => if other < this { other } else { this }
    pub max(this, other i8) i8 => if other > this { other } else { this }
}

i16::{
    pub abs(this) i16 => if this < 0 { -this } else { this }
    pub min(this, other i16) i16 => if other < this { other } else { this }
    pub max(this, other i16) i16 => if other > this { other } else { this }
}

i32::{
    pub abs(this) i32 => if this < 0 { -this } else { this }
    pub min(this, other i32) i32 => if other < this { other } else { this }
    pub max(this, other i32) i32 => if other > this { other } else { this }
}

i64::{
    pub abs(this) i64 => if this < 0 { -this } else { this }
    pub min(this, other i64) i64 => if other < this { other } else { this }
    pub max(this, other i64) i64 => if other > this { other } else { this }
}

i128::{
    pub abs(this) i128 => if this < 0 { -this } else { this }
    pub min(this, other i128) i128 => if other < this { other } else { this }
    pub max(this, other i128) i128 => if other > this { other } else { this }
}

uint::{
    pub min(this, other uint) uint => if other < this { other } else { this }
    pub max(this, other uint) uint => if other > this { other } else { this }
}

u8::{
    pub min(this, other u8) u8 => if other < this { other } else { this }
    pub max(this, other u8) u8 => if other > this { other } else { this }
}

u16::{
    pub min(this, other u16) u16 => if other < this { other } else { this }
    pub max(this, other u16) u16 => if other > this { other } else { this }
}

u32::{
    pub min(this, other u32) u32 => if other < this { other } else { this }
    pub max(this, other u32) u32 => if other > this { other } else { this }
}

u64::{
    pub min(this, other u64) u64 => if other < this { other } else { this }
    pub max(this, other u64) u64 => if other > this { other } else { this }
}

u128::{
    pub min(this, other u128) u128 => if other < this { other } else { this }
    pub max(this, other u128) u128 => if other > this { other } else { this }
}

f32::{
    /// Zero stays positive zero and `NaN` stays `NaN`.
    pub abs(this) f32 => if this <= 0.0 { 0.0 - this } else { this }
    /// The other one when one of the two is `NaN`.
    pub min(this, other f32) f32 => if other < this || this != this { other } else { this }
    pub max(this, other f32) f32 => if other > this || this != this { other } else { this }
}

f64::{
    /// Zero stays positive zero and `NaN` stays `NaN`.
    pub abs(this) f64 => if this <= 0.0 { 0.0 - this } else { this }
    /// The other one when one of the two is `NaN`.
    pub min(this, other f64) f64 => if other < this || this != this { other } else { this }
    pub max(this, other f64) f64 => if other > this || this != this { other } else { this }
}
