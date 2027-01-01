import (
    crate.iter.Len
    crate.fmt.{Formatter, FmtRes}
)

/// Each value at most once, in order. It is a `SortedMap` that keeps nothing for its keys.
pub struct SortedSet<T>(map SortedMap<T, none>)::{
    /// `SortedSet.()`, with nothing in it.
    pub This.() => This(map: SortedMap<T, none>.())

    impl const Len len(&this) uint => this.map.len()

    /// From the least value on.
    pub iter(&this) SortedKeys<T, none>& => this.map.keys()

    pub clear(&mut this) {
        this.map.clear()
    }
}

SortedSet<T>::where T: Ord {
    /// Puts `value` in the set, and says whether it was not there yet. The one that is there stays.
    pub insert(&mut this, value T) bool => this.map.insert(value, {}) is None

    /// Takes `value` out, and says whether it was there.
    pub remove(&mut this, value &T) bool => this.map.remove(value) is Some

    pub contains(&this, value &T) bool => this.map.contains(value)
}

SortedSet<T>::impl PartialEq where T: Ord {
    eq(&this, other &SortedSet<T>) bool {
        if this.len() != other.len() {
            return false
        }
        for value in this.iter() {
            if !other.contains(value) {
                return false
            }
        }
        true
    }
}

SortedSet<T>::impl Eq where T: Ord {}

/// `for value in set` takes the set apart; `for value in &set` reads it.
SortedSet<T>::impl IntoIterator<T> {
    intoIter(this) Remaining<T> => this.map.intoKeys()
}

SortedSet<T>::impl Debug where T: Debug {
    debug(&this, f &mut Formatter&) FmtRes {
        f.write("SortedSet(")?
        for index, value in this.iter() {
            if index > 0 {
                f.write(", ")?
            }
            value.debug(f)?
        }
        f.writeChar(')')
    }
}
