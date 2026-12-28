// std.option: optional values.

#[lang(Option)]
pub enum Option<T>(Some(T), #[pass] None)
