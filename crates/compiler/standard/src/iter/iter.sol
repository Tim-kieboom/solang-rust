// std.iter (docs/PRELUDE.md 8): iteration. A stub: the adaptors come when a mock needs them.

#[lang(iterator)]
pub trait Iterator {
    type Item
    next(&mut this) ?This.Item
}

pub trait IntoIterator<T> {
    intoIter(this) impl Iterator<Item = T> where This: Sized
}

pub trait Cap {
    cap(&this) uint
}

pub trait Len {
    len(&this) uint
    isEmpty(&this) bool => this.len() == 0
    isNotEmpty(&this) bool => this.len() != 0
}

// `a..b`: what is left to count is from `start` up to `end`
#[lang(range)]
pub struct Range<T>(pub start T, pub end T)

// `a..=b`: `done` says that `end` was given, since nothing comes after the largest value of a type
#[lang(rangeInclusive)]
pub struct RangeInclusive<T>(pub start T, pub end T, done bool)
