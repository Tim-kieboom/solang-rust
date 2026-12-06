use utils::define_str_enum;

define_str_enum! {
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    pub enum Keyword {
        For => "for",
        If => "if",
        True => "true",
        False => "false",
    }
}
