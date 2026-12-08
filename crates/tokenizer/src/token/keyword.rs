use utils::define_str_enum;

define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum Keyword {
        As => "as",
        This => "this",
        Crate => "crate",
        Import => "import",

        Pub => "pub",
        Mut => "mut",
        Copy => "copy",
        Const => "const",

        True => "true",
        False => "false",

        If => "if",
        In => "in",
        For => "for",
        Else => "else",
        Match => "match",

        Break => "break",
        Return => "return",
        Continue => "continue",
    }
}
