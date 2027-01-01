// std.collections (docs/PRELUDE.md 8): containers. So far `Map`, and what the arrays are made of.

import (
        crate.ffi.CSize
        crate.mem.{realloc, free, abort, drop, forget, sizeOf, replace}
        crate.ptr.PtrMut
        crate.iter.{Iterator, Len}
        crate.io.eprintln
        crate.panic.panic
)

/// A key of a `Map` with what it holds.
struct Entry<K, V>(key K, value V)

/// Map from a key to a value; iteration order is unspecified. It is searched from the front: hashing needs `Hash`
/// of the keys, which `str` has not yet.
#[lang(map)]
pub struct Map<K, V>(entries [dyn]Entry<K, V>)::{
    /// `Map.()`, with nothing in it.
    pub This.() => This(entries: [dyn]Entry<K, V>.())

    impl const Len len(&this) uint => this.entries.len()
}

Map<K, V>::where K: PartialEq {
    /// Keeps `value` for `key`, and gives the value that was kept for it before. The key that is there stays.
    pub insert(&mut this, key K, value V) ?V {
        match this.indexOf(&key) {
            Some(index) => Some(replace(&mut this.entries[index].value, value)),
            None => {
                this.entries.push(Entry(key: key, value: value))
                None
            },
        }
    }

    pub get(&this, key &K) ?&V => match this.indexOf(key) {
        Some(index) => Some(&this.entries[index].value),
        None => None,
    }

    /// The value of `key`, to change where it is kept.
    pub getMut(&mut this, key &K) ?&mut V => match this.indexOf(key) {
        Some(index) => Some(&mut this.entries[index].value),
        None => None,
    }

    /// Takes `key` out, and gives the value that was kept for it. The last entry takes its place.
    pub remove(&mut this, key &K) ?V {
        index := match this.indexOf(key) {
            .Some(index) => index
            None => return None
        }
        mut taken := match this.entries.pop() {
            .Some(last) => last
            None => return None
        }
        if index < this.entries.len() {
            taken = replace(&mut this.entries[index], taken)
        }
        Some(taken.value)
    }

    pub contains(&this, key &K) bool => this.indexOf(key) is Some

    indexOf(&this, key &K) ?uint {
        for index in 0..this.entries.len() {
            if this.entries[index].key == *key {
                return Some(index)
            }
        }
        None
    }
}

/// What `for key, value in &map` loops over.
pub struct MapItems<K, V>&(entries [&]Entry<K, V>, at uint)

MapItems<K, V>::impl Iterator {
    type Item := (&'This K, &'This V)

    next(&mut this) ?(&'This K, &'This V) {
        if this.at >= this.entries.len() {
            return None
        }
        index := this.at
        this.at += 1
        Some((&this.entries[index].key, &this.entries[index].value))
    }
}

#[lang(mapIter)]
pub(crate) mapIter<K, V>(map &Map<K, V>) MapItems<K, V>& => MapItems(entries: &map.entries, at: 0)

/// What a dropped array still holds. It is a value of its own so that it is dropped when the `drop` of an
/// element panics, which drops the elements after that one and frees the memory.
pub struct Remaining<T>(data PtrMut<T>, at uint, length uint)

Remaining<T>::{
    dropElements(&mut this) {
        for this.at < this.length {
            index := this.at
            this.at += 1
            drop(unsafe { this.data.add(index).read() })
        }
    }

    impl Drop drop(&mut this) {
        this.dropElements()
        unsafe { free(this.data.cast<u8>()) }
    }
}