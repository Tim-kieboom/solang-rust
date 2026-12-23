use utils::{Precedence, define_str_enum};

define_str_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub enum Keyword {
        As => "as",                 Precedence::new(0),
        This => "this",             Precedence::new(0),
        Crate => "crate",           Precedence::new(0),
        Where => "where",           Precedence::new(0),
        Limit => "limit",           Precedence::new(0),
        Import => "import",         Precedence::new(0),

        Struct => "struct",         Precedence::new(0),
        Union => "union",           Precedence::new(0),
        Enum => "enum",             Precedence::new(0),
        Trait => "trait",           Precedence::new(0),

        Pub => "pub",               Precedence::new(0),
        Mut => "mut",               Precedence::new(0),
        Copy => "copy",             Precedence::new(0),
        Const => "const",           Precedence::new(0),

        True => "true",             Precedence::new(0),
        False => "false",           Precedence::new(0),

        If => "if",                 Precedence::new(5),
        For => "for",               Precedence::new(5),
        Else => "else",             Precedence::new(5),
        Match => "match",           Precedence::new(5),
        In => "in",                 Precedence::new(0),

        Break => "break",           Precedence::new(0),
        Return => "return",         Precedence::new(0),
        Continue => "continue",     Precedence::new(0),

        Is => "is",                 Precedence::new(0),
        Implies => "implies",       Precedence::new(0),
        Type => "type",             Precedence::new(0),
        Distinct => "distinct",     Precedence::new(0),
        Impl => "impl",             Precedence::new(0),
        Dyn => "dyn",               Precedence::new(0),
        Unsafe => "unsafe",         Precedence::new(0),
        Undefined => "undefined",   Precedence::new(0),
        Extern => "extern",         Precedence::new(0),

        // reserved for later; the parser reports their use
        Task => "task",             Precedence::new(0),
        Spawn => "spawn",           Precedence::new(0),
        Async => "async",           Precedence::new(0),
        Await => "await",           Precedence::new(0),
    }
}
