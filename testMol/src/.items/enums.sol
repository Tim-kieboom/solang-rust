//! Enums (GRAMMAR 2.8): constant values with `as`, implicit counting and attached methods.

pub enum Color as u8 (Red = 1, Green, Blue = 4)
enum Symbol as str (Plus = "+", Minus = "-", Arrow = "=>")
enum Mode (Fast, Slow)
pub enum Letter as char (A = 'a', B = 'b')
enum Flag as bool (Off = false, On = true)
enum Level as i32 (
    Low = -1,
    Zero,
    High = 10,
)::{
    isHigh(&this) bool => this == Level.High
}
pub(crate) enum Wide as u64 (Small = 1, Large = 0xFFFF_FFFF)

// the generated members
useEnums() {
    sym := Symbol.tryFrom("+")
    text := str.(Symbol.Minus)
    for variant in Symbol.VARIANTS { }
    value := u8.(Color.Blue)
}
