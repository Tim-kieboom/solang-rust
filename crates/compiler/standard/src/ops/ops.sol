// std.ops (docs/PRELUDE.md 8): the operator traits of GRAMMAR 5.15. The impls of the primitives are what a
// bounded type parameter runs; an operator on a primitive itself is built into the compiler.

/// `+`
pub trait Add<Right = This> {
    type Output

    #[operator("+")]
    add(this, right Right) This.Output where This: Sized
}

/// `+=`: without an impl it is `a = a + b` (GRAMMAR 5.15).
pub trait AddAssign<Right = This> {
    #[operator("+=")]
    addAssign(&mut this, right Right) where This: Sized
}

/// `-`
pub trait Sub<Right = This> {
    type Output

    #[operator("-")]
    sub(this, right Right) This.Output where This: Sized
}

/// `-=`: without an impl it is `a = a - b` (GRAMMAR 5.15).
pub trait SubAssign<Right = This> {
    #[operator("-=")]
    subAssign(&mut this, right Right) where This: Sized
}

/// `*`
pub trait Mul<Right = This> {
    type Output

    #[operator("*")]
    mul(this, right Right) This.Output where This: Sized
}

/// `*=`: without an impl it is `a = a * b` (GRAMMAR 5.15).
pub trait MulAssign<Right = This> {
    #[operator("*=")]
    mulAssign(&mut this, right Right) where This: Sized
}

/// `/`
pub trait Div<Right = This> {
    type Output

    #[operator("/")]
    div(this, right Right) This.Output where This: Sized
}

/// `/=`: without an impl it is `a = a / b` (GRAMMAR 5.15).
pub trait DivAssign<Right = This> {
    #[operator("/=")]
    divAssign(&mut this, right Right) where This: Sized
}

/// `%`
pub trait Rem<Right = This> {
    type Output

    #[operator("%")]
    rem(this, right Right) This.Output where This: Sized
}

/// `%=`: without an impl it is `a = a % b` (GRAMMAR 5.15).
pub trait RemAssign<Right = This> {
    #[operator("%=")]
    remAssign(&mut this, right Right) where This: Sized
}

/// `**`
pub trait Pow<Right = This> {
    type Output

    #[operator("**")]
    pow(this, right Right) This.Output where This: Sized
}

/// `**=`: without an impl it is `a = a ** b` (GRAMMAR 5.15).
pub trait PowAssign<Right = This> {
    #[operator("**=")]
    powAssign(&mut this, right Right) where This: Sized
}

/// `&`
pub trait BitAnd<Right = This> {
    type Output

    #[operator("&")]
    bitAnd(this, right Right) This.Output where This: Sized
}

/// `&=`: without an impl it is `a = a & b` (GRAMMAR 5.15).
pub trait BitAndAssign<Right = This> {
    #[operator("&=")]
    bitAndAssign(&mut this, right Right) where This: Sized
}

/// `|`
pub trait BitOr<Right = This> {
    type Output

    #[operator("|")]
    bitOr(this, right Right) This.Output where This: Sized
}

/// `|=`: without an impl it is `a = a | b` (GRAMMAR 5.15).
pub trait BitOrAssign<Right = This> {
    #[operator("|=")]
    bitOrAssign(&mut this, right Right) where This: Sized
}

/// `^`
pub trait BitXor<Right = This> {
    type Output

    #[operator("^")]
    bitXor(this, right Right) This.Output where This: Sized
}

/// `^=`: without an impl it is `a = a ^ b` (GRAMMAR 5.15).
pub trait BitXorAssign<Right = This> {
    #[operator("^=")]
    bitXorAssign(&mut this, right Right) where This: Sized
}

/// `<<`
pub trait Shl<Right = This> {
    type Output

    #[operator("<<")]
    shl(this, right Right) This.Output where This: Sized
}

/// `<<=`: without an impl it is `a = a << b` (GRAMMAR 5.15).
pub trait ShlAssign<Right = This> {
    #[operator("<<=")]
    shlAssign(&mut this, right Right) where This: Sized
}
/// `>>`
pub trait Shr<Right = This> {
    type Output

    #[operator(">>")]
    shr(this, right Right) This.Output where This: Sized
}

/// `>>=`: without an impl it is `a = a >> b` (GRAMMAR 5.15).
pub trait ShrAssign<Right = This> {
    #[operator(">>=")]
    shrAssign(&mut this, right Right) where This: Sized
}

/// prefix `-`. Not bound yet: `-` is the token of `Sub` too (TODO.md, design questions).
pub trait Neg {
    type Output

    neg(this) This.Output where This: Sized
}

/// prefix `!`
pub trait Not {
    type Output

    #[operator("!")]
    not(this) This.Output where This: Sized
}

int::impl Add {
    type Output := int
    #[inline] add(this, right int) This.Output => this + right
}

i8::impl Add {
    type Output := i8
    #[inline] add(this, right i8) This.Output => this + right
}

i16::impl Add {
    type Output := i16
    #[inline] add(this, right i16) This.Output => this + right
}

i32::impl Add {
    type Output := i32
    #[inline] add(this, right i32) This.Output => this + right
}

i64::impl Add {
    type Output := i64
    #[inline] add(this, right i64) This.Output => this + right
}

i128::impl Add {
    type Output := i128
    #[inline] add(this, right i128) This.Output => this + right
}

uint::impl Add {
    type Output := uint
    #[inline] add(this, right uint) This.Output => this + right
}

u8::impl Add {
    type Output := u8
    #[inline] add(this, right u8) This.Output => this + right
}

u16::impl Add {
    type Output := u16
    #[inline] add(this, right u16) This.Output => this + right
}

u32::impl Add {
    type Output := u32
    #[inline] add(this, right u32) This.Output => this + right
}

u64::impl Add {
    type Output := u64
    #[inline] add(this, right u64) This.Output => this + right
}

u128::impl Add {
    type Output := u128
    #[inline] add(this, right u128) This.Output => this + right
}

f32::impl Add {
    type Output := f32
    #[inline] add(this, right f32) This.Output => this + right
}

f64::impl Add {
    type Output := f64
    #[inline] add(this, right f64) This.Output => this + right
}

int::impl Sub {
    type Output := int
    #[inline] sub(this, right int) This.Output => this - right
}

i8::impl Sub {
    type Output := i8
    #[inline] sub(this, right i8) This.Output => this - right
}

i16::impl Sub {
    type Output := i16
    #[inline] sub(this, right i16) This.Output => this - right
}

i32::impl Sub {
    type Output := i32
    #[inline] sub(this, right i32) This.Output => this - right
}

i64::impl Sub {
    type Output := i64
    #[inline] sub(this, right i64) This.Output => this - right
}

i128::impl Sub {
    type Output := i128
    #[inline] sub(this, right i128) This.Output => this - right
}

uint::impl Sub {
    type Output := uint
    #[inline] sub(this, right uint) This.Output => this - right
}

u8::impl Sub {
    type Output := u8
    #[inline] sub(this, right u8) This.Output => this - right
}

u16::impl Sub {
    type Output := u16
    #[inline] sub(this, right u16) This.Output => this - right
}

u32::impl Sub {
    type Output := u32
    #[inline] sub(this, right u32) This.Output => this - right
}

u64::impl Sub {
    type Output := u64
    #[inline] sub(this, right u64) This.Output => this - right
}

u128::impl Sub {
    type Output := u128
    #[inline] sub(this, right u128) This.Output => this - right
}

f32::impl Sub {
    type Output := f32
    #[inline] sub(this, right f32) This.Output => this - right
}

f64::impl Sub {
    type Output := f64
    #[inline] sub(this, right f64) This.Output => this - right
}

int::impl Mul {
    type Output := int
    #[inline] mul(this, right int) This.Output => this * right
}

i8::impl Mul {
    type Output := i8
    #[inline] mul(this, right i8) This.Output => this * right
}

i16::impl Mul {
    type Output := i16
    #[inline] mul(this, right i16) This.Output => this * right
}

i32::impl Mul {
    type Output := i32
    #[inline] mul(this, right i32) This.Output => this * right
}

i64::impl Mul {
    type Output := i64
    #[inline] mul(this, right i64) This.Output => this * right
}

i128::impl Mul {
    type Output := i128
    #[inline] mul(this, right i128) This.Output => this * right
}

uint::impl Mul {
    type Output := uint
    #[inline] mul(this, right uint) This.Output => this * right
}

u8::impl Mul {
    type Output := u8
    #[inline] mul(this, right u8) This.Output => this * right
}

u16::impl Mul {
    type Output := u16
    #[inline] mul(this, right u16) This.Output => this * right
}

u32::impl Mul {
    type Output := u32
    #[inline] mul(this, right u32) This.Output => this * right
}

u64::impl Mul {
    type Output := u64
    #[inline] mul(this, right u64) This.Output => this * right
}

u128::impl Mul {
    type Output := u128
    #[inline] mul(this, right u128) This.Output => this * right
}

f32::impl Mul {
    type Output := f32
    #[inline] mul(this, right f32) This.Output => this * right
}

f64::impl Mul {
    type Output := f64
    #[inline] mul(this, right f64) This.Output => this * right
}

int::impl Div {
    type Output := int
    #[inline] div(this, right int) This.Output => this / right
}

i8::impl Div {
    type Output := i8
    #[inline] div(this, right i8) This.Output => this / right
}

i16::impl Div {
    type Output := i16
    #[inline] div(this, right i16) This.Output => this / right
}

i32::impl Div {
    type Output := i32
    #[inline] div(this, right i32) This.Output => this / right
}

i64::impl Div {
    type Output := i64
    #[inline] div(this, right i64) This.Output => this / right
}

i128::impl Div {
    type Output := i128
    #[inline] div(this, right i128) This.Output => this / right
}

uint::impl Div {
    type Output := uint
    #[inline] div(this, right uint) This.Output => this / right
}

u8::impl Div {
    type Output := u8
    #[inline] div(this, right u8) This.Output => this / right
}

u16::impl Div {
    type Output := u16
    #[inline] div(this, right u16) This.Output => this / right
}

u32::impl Div {
    type Output := u32
    #[inline] div(this, right u32) This.Output => this / right
}

u64::impl Div {
    type Output := u64
    #[inline] div(this, right u64) This.Output => this / right
}

u128::impl Div {
    type Output := u128
    #[inline] div(this, right u128) This.Output => this / right
}

f32::impl Div {
    type Output := f32
    #[inline] div(this, right f32) This.Output => this / right
}

f64::impl Div {
    type Output := f64
    #[inline] div(this, right f64) This.Output => this / right
}

int::impl Rem {
    type Output := int
    #[inline] rem(this, right int) This.Output => this % right
}

i8::impl Rem {
    type Output := i8
    #[inline] rem(this, right i8) This.Output => this % right
}

i16::impl Rem {
    type Output := i16
    #[inline] rem(this, right i16) This.Output => this % right
}

i32::impl Rem {
    type Output := i32
    #[inline] rem(this, right i32) This.Output => this % right
}

i64::impl Rem {
    type Output := i64
    #[inline] rem(this, right i64) This.Output => this % right
}

i128::impl Rem {
    type Output := i128
    #[inline] rem(this, right i128) This.Output => this % right
}

uint::impl Rem {
    type Output := uint
    #[inline] rem(this, right uint) This.Output => this % right
}

u8::impl Rem {
    type Output := u8
    #[inline] rem(this, right u8) This.Output => this % right
}

u16::impl Rem {
    type Output := u16
    #[inline] rem(this, right u16) This.Output => this % right
}

u32::impl Rem {
    type Output := u32
    #[inline] rem(this, right u32) This.Output => this % right
}

u64::impl Rem {
    type Output := u64
    #[inline] rem(this, right u64) This.Output => this % right
}

u128::impl Rem {
    type Output := u128
    #[inline] rem(this, right u128) This.Output => this % right
}

f32::impl Rem {
    type Output := f32
    #[inline] rem(this, right f32) This.Output => this % right
}

f64::impl Rem {
    type Output := f64
    #[inline] rem(this, right f64) This.Output => this % right
}

int::impl Pow {
    type Output := int
    #[inline] pow(this, right int) This.Output => this ** right
}

i8::impl Pow {
    type Output := i8
    #[inline] pow(this, right i8) This.Output => this ** right
}

i16::impl Pow {
    type Output := i16
    #[inline] pow(this, right i16) This.Output => this ** right
}

i32::impl Pow {
    type Output := i32
    #[inline] pow(this, right i32) This.Output => this ** right
}

i64::impl Pow {
    type Output := i64
    #[inline] pow(this, right i64) This.Output => this ** right
}

i128::impl Pow {
    type Output := i128
    #[inline] pow(this, right i128) This.Output => this ** right
}

uint::impl Pow {
    type Output := uint
    #[inline] pow(this, right uint) This.Output => this ** right
}

u8::impl Pow {
    type Output := u8
    #[inline] pow(this, right u8) This.Output => this ** right
}

u16::impl Pow {
    type Output := u16
    #[inline] pow(this, right u16) This.Output => this ** right
}

u32::impl Pow {
    type Output := u32
    #[inline] pow(this, right u32) This.Output => this ** right
}

u64::impl Pow {
    type Output := u64
    #[inline] pow(this, right u64) This.Output => this ** right
}

u128::impl Pow {
    type Output := u128
    #[inline] pow(this, right u128) This.Output => this ** right
}

f32::impl Pow {
    type Output := f32
    #[inline] pow(this, right f32) This.Output => this ** right
}

f64::impl Pow {
    type Output := f64
    #[inline] pow(this, right f64) This.Output => this ** right
}

int::impl BitAnd {
    type Output := int
    #[inline] bitAnd(this, right int) This.Output => this & right
}

i8::impl BitAnd {
    type Output := i8
    #[inline] bitAnd(this, right i8) This.Output => this & right
}

i16::impl BitAnd {
    type Output := i16
    #[inline] bitAnd(this, right i16) This.Output => this & right
}

i32::impl BitAnd {
    type Output := i32
    #[inline] bitAnd(this, right i32) This.Output => this & right
}

i64::impl BitAnd {
    type Output := i64
    #[inline] bitAnd(this, right i64) This.Output => this & right
}

i128::impl BitAnd {
    type Output := i128
    #[inline] bitAnd(this, right i128) This.Output => this & right
}

uint::impl BitAnd {
    type Output := uint
    #[inline] bitAnd(this, right uint) This.Output => this & right
}

u8::impl BitAnd {
    type Output := u8
    #[inline] bitAnd(this, right u8) This.Output => this & right
}

u16::impl BitAnd {
    type Output := u16
    #[inline] bitAnd(this, right u16) This.Output => this & right
}

u32::impl BitAnd {
    type Output := u32
    #[inline] bitAnd(this, right u32) This.Output => this & right
}

u64::impl BitAnd {
    type Output := u64
    #[inline] bitAnd(this, right u64) This.Output => this & right
}

u128::impl BitAnd {
    type Output := u128
    #[inline] bitAnd(this, right u128) This.Output => this & right
}

bool::impl BitAnd {
    type Output := bool
    #[inline] bitAnd(this, right bool) This.Output => this & right
}

int::impl BitOr {
    type Output := int
    #[inline] bitOr(this, right int) This.Output => this | right
}

i8::impl BitOr {
    type Output := i8
    #[inline] bitOr(this, right i8) This.Output => this | right
}

i16::impl BitOr {
    type Output := i16
    #[inline] bitOr(this, right i16) This.Output => this | right
}

i32::impl BitOr {
    type Output := i32
    #[inline] bitOr(this, right i32) This.Output => this | right
}

i64::impl BitOr {
    type Output := i64
    #[inline] bitOr(this, right i64) This.Output => this | right
}

i128::impl BitOr {
    type Output := i128
    #[inline] bitOr(this, right i128) This.Output => this | right
}

uint::impl BitOr {
    type Output := uint
    #[inline] bitOr(this, right uint) This.Output => this | right
}

u8::impl BitOr {
    type Output := u8
    #[inline] bitOr(this, right u8) This.Output => this | right
}

u16::impl BitOr {
    type Output := u16
    #[inline] bitOr(this, right u16) This.Output => this | right
}

u32::impl BitOr {
    type Output := u32
    #[inline] bitOr(this, right u32) This.Output => this | right
}

u64::impl BitOr {
    type Output := u64
    #[inline] bitOr(this, right u64) This.Output => this | right
}

u128::impl BitOr {
    type Output := u128
    #[inline] bitOr(this, right u128) This.Output => this | right
}

bool::impl BitOr {
    type Output := bool
    #[inline] bitOr(this, right bool) This.Output => this | right
}

int::impl BitXor {
    type Output := int
    #[inline] bitXor(this, right int) This.Output => this ^ right
}

i8::impl BitXor {
    type Output := i8
    #[inline] bitXor(this, right i8) This.Output => this ^ right
}

i16::impl BitXor {
    type Output := i16
    #[inline] bitXor(this, right i16) This.Output => this ^ right
}

i32::impl BitXor {
    type Output := i32
    #[inline] bitXor(this, right i32) This.Output => this ^ right
}

i64::impl BitXor {
    type Output := i64
    #[inline] bitXor(this, right i64) This.Output => this ^ right
}

i128::impl BitXor {
    type Output := i128
    #[inline] bitXor(this, right i128) This.Output => this ^ right
}

uint::impl BitXor {
    type Output := uint
    #[inline] bitXor(this, right uint) This.Output => this ^ right
}

u8::impl BitXor {
    type Output := u8
    #[inline] bitXor(this, right u8) This.Output => this ^ right
}

u16::impl BitXor {
    type Output := u16
    #[inline] bitXor(this, right u16) This.Output => this ^ right
}

u32::impl BitXor {
    type Output := u32
    #[inline] bitXor(this, right u32) This.Output => this ^ right
}

u64::impl BitXor {
    type Output := u64
    #[inline] bitXor(this, right u64) This.Output => this ^ right
}

u128::impl BitXor {
    type Output := u128
    #[inline] bitXor(this, right u128) This.Output => this ^ right
}

bool::impl BitXor {
    type Output := bool
    #[inline] bitXor(this, right bool) This.Output => this ^ right
}

int::impl Shl {
    type Output := int
    #[inline] shl(this, right int) This.Output => this << right
}

i8::impl Shl {
    type Output := i8
    #[inline] shl(this, right i8) This.Output => this << right
}

i16::impl Shl {
    type Output := i16
    #[inline] shl(this, right i16) This.Output => this << right
}

i32::impl Shl {
    type Output := i32
    #[inline] shl(this, right i32) This.Output => this << right
}

i64::impl Shl {
    type Output := i64
    #[inline] shl(this, right i64) This.Output => this << right
}

i128::impl Shl {
    type Output := i128
    #[inline] shl(this, right i128) This.Output => this << right
}

uint::impl Shl {
    type Output := uint
    #[inline] shl(this, right uint) This.Output => this << right
}

u8::impl Shl {
    type Output := u8
    #[inline] shl(this, right u8) This.Output => this << right
}

u16::impl Shl {
    type Output := u16
    #[inline] shl(this, right u16) This.Output => this << right
}

u32::impl Shl {
    type Output := u32
    #[inline] shl(this, right u32) This.Output => this << right
}

u64::impl Shl {
    type Output := u64
    #[inline] shl(this, right u64) This.Output => this << right
}

u128::impl Shl {
    type Output := u128
    #[inline] shl(this, right u128) This.Output => this << right
}

int::impl Shr {
    type Output := int
    #[inline] shr(this, right int) This.Output => this >> right
}

i8::impl Shr {
    type Output := i8
    #[inline] shr(this, right i8) This.Output => this >> right
}

i16::impl Shr {
    type Output := i16
    #[inline] shr(this, right i16) This.Output => this >> right
}

i32::impl Shr {
    type Output := i32
    #[inline] shr(this, right i32) This.Output => this >> right
}

i64::impl Shr {
    type Output := i64
    #[inline] shr(this, right i64) This.Output => this >> right
}

i128::impl Shr {
    type Output := i128
    #[inline] shr(this, right i128) This.Output => this >> right
}

uint::impl Shr {
    type Output := uint
    #[inline] shr(this, right uint) This.Output => this >> right
}

u8::impl Shr {
    type Output := u8
    #[inline] shr(this, right u8) This.Output => this >> right
}

u16::impl Shr {
    type Output := u16
    #[inline] shr(this, right u16) This.Output => this >> right
}

u32::impl Shr {
    type Output := u32
    #[inline] shr(this, right u32) This.Output => this >> right
}

u64::impl Shr {
    type Output := u64
    #[inline] shr(this, right u64) This.Output => this >> right
}

u128::impl Shr {
    type Output := u128
    #[inline] shr(this, right u128) This.Output => this >> right
}

int::impl Neg {
    type Output := int
    #[inline] neg(this) This.Output => -this
}

i8::impl Neg {
    type Output := i8
    #[inline] neg(this) This.Output => -this
}

i16::impl Neg {
    type Output := i16
    #[inline] neg(this) This.Output => -this
}

i32::impl Neg {
    type Output := i32
    #[inline] neg(this) This.Output => -this
}

i64::impl Neg {
    type Output := i64
    #[inline] neg(this) This.Output => -this
}

i128::impl Neg {
    type Output := i128
    #[inline] neg(this) This.Output => -this
}

f32::impl Neg {
    type Output := f32
    #[inline] neg(this) This.Output => -this
}

f64::impl Neg {
    type Output := f64
    #[inline] neg(this) This.Output => -this
}

int::impl Not {
    type Output := int
    #[inline] not(this) This.Output => !this
}

i8::impl Not {
    type Output := i8
    #[inline] not(this) This.Output => !this
}

i16::impl Not {
    type Output := i16
    #[inline] not(this) This.Output => !this
}

i32::impl Not {
    type Output := i32
    #[inline] not(this) This.Output => !this
}

i64::impl Not {
    type Output := i64
    #[inline] not(this) This.Output => !this
}

i128::impl Not {
    type Output := i128
    #[inline] not(this) This.Output => !this
}

uint::impl Not {
    type Output := uint
    #[inline] not(this) This.Output => !this
}

u8::impl Not {
    type Output := u8
    #[inline] not(this) This.Output => !this
}

u16::impl Not {
    type Output := u16
    #[inline] not(this) This.Output => !this
}

u32::impl Not {
    type Output := u32
    #[inline] not(this) This.Output => !this
}

u64::impl Not {
    type Output := u64
    #[inline] not(this) This.Output => !this
}

u128::impl Not {
    type Output := u128
    #[inline] not(this) This.Output => !this
}

bool::impl Not {
    type Output := bool
    #[inline] not(this) This.Output => !this
}
