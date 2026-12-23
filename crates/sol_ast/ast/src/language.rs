/// The language of a source file (GOL.md 1): sol and gol share a syntax core, a package is all one or all the other.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum Language {
    #[default]
    Sol,
    Gol,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::Sol, Language::Gol];

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Language::Sol => "sol",
            Language::Gol => "gol",
        }
    }

    /// The language of a file with this extension.
    pub fn from_extension(extension: &str) -> Option<Language> {
        Language::ALL
            .into_iter()
            .find(|language| language.extension() == extension)
    }
}
