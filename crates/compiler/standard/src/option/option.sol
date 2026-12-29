// std.option: optional values.

#[lang(Option)]
pub enum Option<T>(Some(T), #[pass] None)

// until a head may nest a type parameter, as `Option<Option<T>>` does:
// Option<Option<T>>::{
//     pub const flatten(this) Option<T> {
//         match this {
//             Some(op) => op,
//             Some(None) | None => None,
//         }
//     }
// }
