// std.collections (docs/PRELUDE.md 8): containers. So far `Map`, and what the arrays are made of.

import (
        crate.ffi.CSize
        crate.mem.{realloc, free, abort, drop, forget, sizeOf, replace}
        crate.ptr.PtrMut
        crate.cmp.Hasher
        crate.fmt.{Formatter, FmtRes}
        crate.iter.{Iterator, Len}
        crate.io.eprintln
        crate.panic.panic
)

/// A key of a `Map` with what it holds.
struct Entry<K, V>(key K, value V)

/// Map from a key to a value; iteration order is unspecified. It is a hash map: `entries` holds the keys with
/// their values, and `slots` finds them. A slot is zero when it is free, and else one more than the place of an
/// entry. A key is looked for from the slot its hash names onwards, until a free one.
#[lang(map)]
pub struct Map<K, V>(entries [dyn]Entry<K, V>, slots [dyn]uint)::{
    /// `Map.()`, with nothing in it.
    pub This.() => This(entries: [dyn]Entry<K, V>.(), slots: [dyn]uint.())

    impl const Len len(&this) uint => this.entries.len()
}

Map<K, V>::where K: Hash + Eq {
    /// Keeps `value` for `key`, and gives the value that was kept for it before. The key that is there stays.
    pub insert(&mut this, key K, value V) ?V {
        match this.indexOf(&key) {
            Some(index) => Some(replace(&mut this.entries[index].value, value)),
            None => {
                this.entries.push(Entry(key: key, value: value))
                // at most three in four slots are taken, so that a search soon meets a free one
                if this.entries.len() * 4 > this.slots.len() * 3 {
                    this.grow()
                } else {
                    this.place(this.entries.len() - 1)
                }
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
        this.free(this.slotOf(key))
        last := this.entries.len() - 1
        if index < last {
            moved := this.slotOf(&this.entries[last].key)
            this.slots[moved] = index + 1
        }
        mut taken := match this.entries.pop() {
            .Some(entry) => entry
            None => return None
        }
        if index < this.entries.len() {
            taken = replace(&mut this.entries[index], taken)
        }
        Some(taken.value)
    }

    pub contains(&this, key &K) bool => this.indexOf(key) is Some

    indexOf(&this, key &K) ?uint {
        if this.slots.isEmpty() {
            return None
        }
        slot := this.slotOf(key)
        if this.slots[slot] == 0 {
            None
        } else {
            Some(this.slots[slot] - 1)
        }
    }

    /// The slot of `key`, or the free one where it would go. There are slots, and one of them is free.
    slotOf(&this, key &K) uint {
        mask := this.slots.len() - 1
        mut slot := hashOf(key) & mask
        for this.slots[slot] != 0 && this.entries[this.slots[slot] - 1].key != *key {
            slot = (slot + 1) & mask
        }
        slot
    }

    place(&mut this, index uint) {
        slot := this.slotOf(&this.entries[index].key)
        this.slots[slot] = index + 1
    }

    /// Twice the slots, a power of two, and every entry placed anew.
    grow(&mut this) {
        size := if this.slots.isEmpty() { 8uint } else { this.slots.len() * 2 }
        mut slots := [dyn]uint.()
        for _ in 0..size { slots.push(0) }
        this.slots = slots
        for index in 0..this.entries.len() { this.place(index) }
    }

    /// Frees the slot `from`. What was placed past it moves back, so that no search stops short of it.
    free(&mut this, from uint) {
        size := this.slots.len()
        mask := size - 1
        mut hole := from
        mut next := (from + 1) & mask
        for this.slots[next] != 0 {
            wanted := hashOf(&this.entries[this.slots[next] - 1].key) & mask
            // it may go back to the hole when the hole is on its way from the slot it wanted
            if ((next + size - wanted) & mask) >= ((next + size - hole) & mask) {
                this.slots[hole] = this.slots[next]
                hole = next
            }
            next = (next + 1) & mask
        }
        this.slots[hole] = 0
    }
}

hashOf<K: Hash>(key &K) uint {
    mut hasher := Hasher.()
    key.hash(&mut hasher)
    uint.lossy(hasher.finish())
}

/// The same keys with equal values: where they are kept says nothing.
Map<K, V>::impl PartialEq where K: Hash + Eq, V: PartialEq {
    eq(&this, other &Map<K, V>) bool {
        if this.len() != other.len() {
            return false
        }
        for index in 0..this.entries.len() {
            entry := &this.entries[index]
            match other.get(&entry.key) {
                Some(value) => { if *value != entry.value { return false } },
                None => return false,
            }
        }
        true
    }
}

Map<K, V>::impl Eq where K: Hash + Eq, V: Eq {}

/// The entries, without the slots that find them.
Map<K, V>::impl Debug where K: Debug, V: Debug {
    debug(&this, f &mut Formatter&) FmtRes {
        f.write("Map(entries: ")?
        this.entries.debug(f)?
        f.writeChar(')')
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