use utils::define_str_enum;

define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum Symbol {
        Add => "+",
        Sub => "-",
        Mul => "*",
        Div => "/",
        Rem => "%",

        And => "&",
        Or => "|",
        Xor => "^",
        ShiftLeft => "<<",
        ShiftRight => ">>",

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
        Arraw => "=>",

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
        SemiColon => ";",
        ELLIPSIS => "...",

        RoundOpen => "(",
        RoundClose => ")",
        CurlyOpen => "{",
        CurlyClose => "}",
        SquareOpen => "[",
        SquareClose => "]",

        Hash => "#",
    }
}
