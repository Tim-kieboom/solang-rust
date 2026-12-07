use utils::define_str_enum;

define_str_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum Keyword {
        Import => "import",
        Const => "const",
        Copy => "copy",
        Mut => "mut",
        Pub => "pub",
        As => "as",
        For => "for",
        In => "in",
        If => "if",
        Else => "else",
        Match => "match",
        True => "true",
        False => "false",
    }
}
