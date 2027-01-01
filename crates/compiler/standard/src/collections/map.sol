import (
    crate.cmp.Hasher
    crate.iter.{Iterator, Len}
    crate.fmt.{Formatter, FmtRes}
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

    /// Each key with its value.
    pub iter(&this) MapItems<K, V>& => MapItems(entries: &this.entries, at: 0)

    pub keys(&this) MapKeys<K, V>& => MapKeys(items: this.iter())

    pub values(&this) MapValues<K, V>& => MapValues(items: this.iter())

    /// Takes every key out. The room it was in is kept.
    pub clear(&mut this) {
        this.entries.clear()
        for slot in 0..this.slots.len() { this.slots[slot] = 0 }
    }
}

Map<K, V>::{
    /// The keys with their values, which the map is taken apart for.
    pub(crate) intoPairs(this) [dyn](K, V) {
        mut pairs := [dyn](K, V).()
        for entry in this.entries {
            pairs.push((entry.key, entry.value))
        }
        pairs
    }

    /// The keys, which the map is taken apart for.
    pub(crate) intoKeys(this) Remaining<K> {
        mut keys := [dyn]K.()
        for (key, _) in this.intoPairs() {
            keys.push(key)
        }
        keys.intoIter()
    }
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

// The interpreter provides this, and `runtime/hash.c` of the backend for a built program: the number of
// `SOL_HASH_SEED`, or one drawn when the program starts, so that keys cannot be picked to collide. It is the
// runtime's own setting and no capability (GRAMMAR 11).
extern "C" (
    unsafe solHashSeed() u64
)

hashOf<K: Hash>(key &K) uint {
    mut hasher := Hasher.()
    hasher.write(unsafe { solHashSeed() })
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

/// `for entry in map` takes the map apart; `for entry in &map` reads it. The order is the map's own.
Map<K, V>::impl IntoIterator<(K, V)> {
    intoIter(this) Remaining<(K, V)> => this.intoPairs().intoIter()
}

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

/// What `Map.keys` gives.
pub struct MapKeys<K, V>&(items MapItems<K, V>&)

MapKeys<K, V>::impl Iterator {
    type Item := &'This K

    next(&mut this) ?&'This K => match this.items.next() {
        Some((key, _)) => Some(key),
        None => None,
    }
}

/// What `Map.values` gives.
pub struct MapValues<K, V>&(items MapItems<K, V>&)

MapValues<K, V>::impl Iterator {
    type Item := &'This V

    next(&mut this) ?&'This V => match this.items.next() {
        Some((_, value)) => Some(value),
        None => None,
    }
}
