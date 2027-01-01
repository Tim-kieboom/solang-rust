// std.ops (docs/PRELUDE.md 8): the operator traits of GRAMMAR 5.15. The impls of the primitives, in
// `impls.sol`, are what a bounded type parameter runs; an operator on a primitive itself is built into the compiler.

/// `*x`, and fields and methods reached through a type (GRAMMAR 5.15).
#[lang(Deref)]
pub trait Deref {
    type Target

    deref(&this) &This.Target
}

/// `Deref` through which what is reached is changed.
#[lang(DerefMut)]
pub trait DerefMut: Deref {
    derefMut(&mut this) &mut This.Target
}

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

/// Runs when a value that is still owned goes out of scope (GRAMMAR 5.16). It is not called as a method, and a
/// type that has it is not `AutoClone`.
#[lang(Drop)]
pub trait Drop {
    drop(&mut this)
}
