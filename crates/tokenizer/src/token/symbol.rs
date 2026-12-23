use utils::define_str_enum;

define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum Symbol {
        Add => "+",
        Sub => "-",
        Mul => "*",
        Pow => "**",
        Div => "/",
        Rem => "%",
        Root => "</",

        And => "&",
        Or => "|",
        Xor => "^",
        ShiftLeft => "<<",
        ShiftRight => ">>",

        // overflow operators (GRAMMAR 12.4): wrapping, saturating, checked
        AddWrap => "+%",
        SubWrap => "-%",
        MulWrap => "*%",
        AddSat => "+|",
        SubSat => "-|",
        MulSat => "*|",
        AddChecked => "+?",
        SubChecked => "-?",
        MulChecked => "*?",
        DivChecked => "/?",
        RemChecked => "%?",

        AddWrapAssign => "+%=",
        SubWrapAssign => "-%=",
        MulWrapAssign => "*%=",
        AddSatAssign => "+|=",
        SubSatAssign => "-|=",
        MulSatAssign => "*|=",

        AddAssign => "+=",
        SubAssign => "-=",
        MulAssign => "*=",
        DivAssign => "/=",
        RemAssign => "%=",

        AndAssign => "&=",
        OrAssign => "|=",
        XorAssign => "^=",
        ShiftLeftAssign => "<<=",
        ShiftRightAssign => ">>=",

        NotEq => "!=",
        LesserEQ => "<=",
        GreaterEq => ">=",

        LogicalAnd => "&&",
        LogicalOr => "||",
        Arrow => "=>",
        ThinArrow => "->",

        Eq => "==",
        Assign => "=",
        Declare => ":=",
        Lesser => "<",
        Greater => ">",
        Not => "!",
        Question => "?",

        Dot => ".",
        Comma => ",",
        Colon => ":",
        ColonColon => "::",
        SemiColon => ";",
        Range => "..",
        RangeInclusive => "..=",
        Ellipsis => "...",

        RoundOpen => "(",
        RoundClose => ")",
        CurlyOpen => "{",
        CurlyClose => "}",
        SquareOpen => "[",
        SquareClose => "]",

        Hash => "#",
        At => "@",
    }
}
