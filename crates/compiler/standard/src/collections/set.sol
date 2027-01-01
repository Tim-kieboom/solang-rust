import (
    crate.cmp.Hasher
    crate.iter.Len
    crate.fmt.{Formatter, FmtRes}
)

/// Each value at most once; iteration order is unspecified. It is a `Map` that keeps nothing for its keys.
pub struct Set<T>(map Map<T, none>)::{
    /// `Set.()`, with nothing in it.
    pub This.() => This(map: Map<T, none>.())

    impl const Len len(&this) uint => this.map.len()

    pub iter(&this) MapKeys<T, none>& => this.map.keys()

    /// Takes every value out. The room it was in is kept.
    pub clear(&mut this) {
        this.map.clear()
    }
}

Set<T>::where T: Hash + Eq {
    /// Puts `value` in the set, and says whether it was not there yet. The one that is there stays.
    pub insert(&mut this, value T) bool => this.map.insert(value, {}) is None

    /// Takes `value` out, and says whether it was there.
    pub remove(&mut this, value &T) bool => this.map.remove(value) is Some

    pub contains(&this, value &T) bool => this.map.contains(value)
}

/// The same values: where they are kept says nothing.
Set<T>::impl PartialEq where T: Hash + Eq {
    eq(&this, other &Set<T>) bool {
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

Set<T>::impl Eq where T: Hash + Eq {}

/// `for value in set` takes the set apart; `for value in &set` reads it.
Set<T>::impl IntoIterator<T> {
    intoIter(this) Remaining<T> => this.map.intoKeys()
}

Set<T>::impl Debug where T: Debug {
    debug(&this, f &mut Formatter&) FmtRes {
        f.write("Set(")?
        for index, value in this.iter() {
            if index > 0 {
                f.write(", ")?
            }
            value.debug(f)?
        }
        f.writeChar(')')
    }
}
