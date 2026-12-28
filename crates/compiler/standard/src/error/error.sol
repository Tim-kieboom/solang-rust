// std.error (docs/PRELUDE.md 8): results and errors.

#[lang(Res)]
pub enum Res<T, E>(Ok(T), #[pass] Err(E))

/// What an error type implements (docs/PRELUDE.md 2). Explicit.
pub trait Error: Display + Debug {}
