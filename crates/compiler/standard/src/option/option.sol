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

import crate.mem.replace

Option<T>::{
    /// What this holds, which leaves `None` behind.
    pub take(&mut this) ?T => replace(this, None)

    /// `Ok` of the value, or `Err` of `error` when there is none.
    pub okOr<E>(this, error E) Res<T, E> => match this {
        Some(value) => Ok(value),
        None => Err(error),
    }
}
