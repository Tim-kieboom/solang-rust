// std.char (docs/PRELUDE.md 4, 8): what a `char` is. The classes are those of ASCII until there are tables.

char::{
    pub isDigit(this) bool => this >= '0' && this <= '9'

    pub isAlpha(this) bool => this >= 'a' && this <= 'z' || this >= 'A' && this <= 'Z'

    /// How many bytes this takes in UTF-8.
    pub lenUtf8(this) uint {
        code := u32.(this)
        if code < 0x80 { 1 } else if code < 0x800 { 2 } else if code < 0x10000 { 3 } else { 4 }
    }
}
