// std.iter (docs/PRELUDE.md 8): iteration. A stub: the adaptors come when a mock needs them.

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
