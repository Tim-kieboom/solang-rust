// std.cmp (docs/PRELUDE.md 8): ordering. A stub: `min`, `max`, `clamp` and `Reverse<T>` come when a mock needs them
// (the prelude has `min` and `max` for now).

pub enum Ordering(
    Less,
    Equal,
    Greater,
)
