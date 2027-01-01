// `SortedMap` is a B-tree. A node holds its entries in the order of their keys, and one child more than
// entries, unless it is a leaf: the keys of `children[i]` lie between those of `entries[i - 1]` and `entries[i]`.
// Every node but the root holds at least `DEGREE - 1` entries and at most `FULL`. The nodes are the elements
// of one array and name each other by their place in it.

import (
    crate.iter.{Iterator, Len}
    crate.fmt.{Formatter, FmtRes}
    crate.mem.replace
)

const DEGREE uint := 6
const FULL uint := 11

/// A key of a `SortedMap` with what it holds.
struct SortedEntry<K, V>(key K, value V)

struct Node<K, V>(entries [dyn]SortedEntry<K, V>, children [dyn]uint)::{
    isLeaf(&this) bool => this.children.isEmpty()
}

/// Map from a key to a value, in the order of the keys.
#[lang(sortedMap)]
pub struct SortedMap<K, V>(nodes [dyn]Node<K, V>, unused [dyn]uint, root uint, length uint)::{
    /// `SortedMap.()`, with nothing in it.
    pub This.() => This(nodes: [dyn]Node<K, V>.(), unused: [dyn]uint.(), root: 0, length: 0)

    impl const Len len(&this) uint => this.length

    /// Each key with its value, from the least key on.
    pub iter(&this) SortedItems<K, V>& {
        mut items := SortedItems(nodes: &this.nodes, path: [dyn](uint, uint).())
        if this.length > 0 {
            items.descend(this.root)
        }
        items
    }

    pub keys(&this) SortedKeys<K, V>& => SortedKeys(items: this.iter())

    pub values(&this) SortedValues<K, V>& => SortedValues(items: this.iter())

    /// Takes every key out.
    pub clear(&mut this) {
        this.nodes.clear()
        this.unused.clear()
        this.root = 0
        this.length = 0
    }
}

SortedMap<K, V>::where K: Ord {
    /// Keeps `value` for `key`, and gives the value that was kept for it before. The key that is there stays.
    pub insert(&mut this, key K, value V) ?V {
        match this.find(&key) {
            Some((node, at)) => Some(replace(&mut this.nodes[node].entries[at].value, value)),
            None => {
                this.add(SortedEntry(key: key, value: value))
                None
            },
        }
    }

    pub get(&this, key &K) ?&V => match this.find(key) {
        Some((node, at)) => Some(&this.nodes[node].entries[at].value),
        None => None,
    }

    /// The value of `key`, to change where it is kept.
    pub getMut(&mut this, key &K) ?&mut V => match this.find(key) {
        Some((node, at)) => Some(&mut this.nodes[node].entries[at].value),
        None => None,
    }

    pub contains(&this, key &K) bool => this.find(key) is Some

    /// Takes `key` out, and gives the value that was kept for it.
    pub remove(&mut this, key &K) ?V {
        if this.find(key) is None {
            return None
        }
        // Down to where the entry of `key` can be taken out, and each node entered has an entry to spare. The walk
        // is here: a method that changes the tree and takes `key` would seem to keep what `key` borrows.
        mut node := this.root
        mut at := this.placeIn(node, key)
        for !this.holds(node, at, key) || !this.isSettled(node, at) {
            child := if this.holds(node, at, key) {
                this.merge(node, at)
                at
            } else {
                this.fill(node, at)
            }
            node = this.nodes[node].children[child]
            at = this.placeIn(node, key)
        }
        taken := this.extract(node, at)
        this.length -= 1
        root := this.root
        if this.nodes[root].entries.isEmpty() && !this.nodes[root].isLeaf() {
            this.root = this.nodes[root].children.removeFirst()
            this.unused.push(root)
        }
        Some(taken.value)
    }

    /// The node that holds `key`, and where in it.
    find(&this, key &K) ?(uint, uint) {
        if this.length == 0 {
            return None
        }
        mut node := this.root
        for {
            at := this.placeIn(node, key)
            if this.holds(node, at, key) {
                return Some((node, at))
            }
            if this.nodes[node].isLeaf() {
                return None
            }
            node = this.nodes[node].children[at]
        }
    }

    /// How many entries of `node` have a key below `key`.
    placeIn(&this, node uint, key &K) uint {
        mut at := 0uint
        for at < this.nodes[node].entries.len() && this.nodes[node].entries[at].key < *key {
            at += 1
        }
        at
    }

    holds(&this, node uint, at uint, key &K) bool =>
        at < this.nodes[node].entries.len() && this.nodes[node].entries[at].key == *key

    /// Puts in an entry whose key is not there. A full node is split on the way down, so that there is room
    /// where the entry ends up.
    add(&mut this, entry SortedEntry<K, V>) {
        if this.nodes.isEmpty() {
            this.root = this.emptyNode()
        }
        if this.nodes[this.root].entries.len() == FULL {
            above := this.emptyNode()
            this.nodes[above].children.push(this.root)
            this.root = above
            this.split(above, 0)
        }
        mut node := this.root
        for !this.nodes[node].isLeaf() {
            mut at := this.placeIn(node, &entry.key)
            if this.nodes[this.nodes[node].children[at]].entries.len() == FULL {
                this.split(node, at)
                if this.nodes[node].entries[at].key < entry.key {
                    at += 1
                }
            }
            node = this.nodes[node].children[at]
        }
        at := this.placeIn(node, &entry.key)
        this.nodes[node].entries.insert(at, entry)
        this.length += 1
    }

    emptyNode(&mut this) uint {
        if this.unused.pop() is Some(node) {
            return node
        }
        this.nodes.push(Node(entries: [dyn]SortedEntry<K, V>.(), children: [dyn]uint.()))
        this.nodes.len() - 1
    }

    /// Makes two nodes of the full child at `at` of `parent`, which gets the entry between them.
    split(&mut this, parent uint, at uint) {
        left := this.nodes[parent].children[at]
        right := this.emptyNode()
        for this.nodes[left].entries.len() > DEGREE {
            moved := this.nodes[left].entries.remove(DEGREE)
            this.nodes[right].entries.push(moved)
        }
        for this.nodes[left].children.len() > DEGREE {
            moved := this.nodes[left].children.remove(DEGREE)
            this.nodes[right].children.push(moved)
        }
        middle := this.nodes[left].entries.remove(DEGREE - 1)
        this.nodes[parent].entries.insert(at, middle)
        this.nodes[parent].children.insert(at + 1, right)
    }

    /// Whether the child at `at` of `node` can give an entry away.
    hasSpare(&this, node uint, at uint) bool => this.nodes[this.nodes[node].children[at]].entries.len() >= DEGREE

    /// Whether the entry at `at` of `node` can be taken out there: a leaf gives it, and an inner node needs a
    /// child beside it that can give one in its place.
    isSettled(&this, node uint, at uint) bool =>
        this.nodes[node].isLeaf() || this.hasSpare(node, at) || this.hasSpare(node, at + 1)

    /// Takes the entry at `at` of `node` out, which is settled there.
    extract(&mut this, node uint, at uint) SortedEntry<K, V> {
        if this.nodes[node].isLeaf() {
            return this.nodes[node].entries.remove(at)
        }
        // an entry of an inner node is replaced by the one before or after it, which a leaf holds
        other := if this.hasSpare(node, at) {
            this.takeLast(this.nodes[node].children[at])
        } else {
            this.takeFirst(this.nodes[node].children[at + 1])
        }
        replace(&mut this.nodes[node].entries[at], other)
    }

    takeFirst(&mut this, node uint) SortedEntry<K, V> {
        if this.nodes[node].isLeaf() {
            return this.nodes[node].entries.removeFirst()
        }
        child := this.fill(node, 0)
        this.takeFirst(this.nodes[node].children[child])
    }

    takeLast(&mut this, node uint) SortedEntry<K, V> {
        if this.nodes[node].isLeaf() {
            last := this.nodes[node].entries.len() - 1
            return this.nodes[node].entries.remove(last)
        }
        child := this.fill(node, this.nodes[node].children.len() - 1)
        this.takeLast(this.nodes[node].children[child])
    }

    /// Gives the child at `at` of `node` an entry to spare, from a neighbour or by joining it with one, and
    /// gives where that child is then.
    fill(&mut this, node uint, at uint) uint {
        if this.nodes[this.nodes[node].children[at]].entries.len() >= DEGREE {
            return at
        }
        if at > 0 && this.nodes[this.nodes[node].children[at - 1]].entries.len() >= DEGREE {
            this.turnRight(node, at - 1)
            return at
        }
        if at + 1 == this.nodes[node].children.len() {
            this.merge(node, at - 1)
            return at - 1
        }
        if this.nodes[this.nodes[node].children[at + 1]].entries.len() >= DEGREE {
            this.turnLeft(node, at)
        } else {
            this.merge(node, at)
        }
        at
    }

    /// The last entry of the child at `at` goes up to `node`, and the one it replaces down to the next child.
    turnRight(&mut this, node uint, at uint) {
        left := this.nodes[node].children[at]
        right := this.nodes[node].children[at + 1]
        last := this.nodes[left].entries.len() - 1
        up := this.nodes[left].entries.remove(last)
        down := replace(&mut this.nodes[node].entries[at], up)
        this.nodes[right].entries.insert(0, down)
        if !this.nodes[left].isLeaf() {
            child := this.nodes[left].children.remove(last + 1)
            this.nodes[right].children.insert(0, child)
        }
    }

    /// The first entry of the child past `at` goes up to `node`, and the one it replaces down to the child
    /// before it.
    turnLeft(&mut this, node uint, at uint) {
        left := this.nodes[node].children[at]
        right := this.nodes[node].children[at + 1]
        up := this.nodes[right].entries.removeFirst()
        down := replace(&mut this.nodes[node].entries[at], up)
        this.nodes[left].entries.push(down)
        if !this.nodes[right].isLeaf() {
            child := this.nodes[right].children.removeFirst()
            this.nodes[left].children.push(child)
        }
    }

    /// Joins the children on both sides of the entry at `at` of `node`, with that entry between them.
    merge(&mut this, node uint, at uint) {
        left := this.nodes[node].children[at]
        right := this.nodes[node].children.remove(at + 1)
        between := this.nodes[node].entries.remove(at)
        this.nodes[left].entries.push(between)
        for this.nodes[right].entries.isNotEmpty() {
            moved := this.nodes[right].entries.removeFirst()
            this.nodes[left].entries.push(moved)
        }
        for this.nodes[right].children.isNotEmpty() {
            moved := this.nodes[right].children.removeFirst()
            this.nodes[left].children.push(moved)
        }
        this.unused.push(right)
    }
}

/// The same keys with equal values.
SortedMap<K, V>::impl PartialEq where K: Ord, V: PartialEq {
    eq(&this, other &SortedMap<K, V>) bool {
        if this.len() != other.len() {
            return false
        }
        for (key, value) in this.iter() {
            match other.get(key) {
                Some(found) => { if *found != *value { return false } },
                None => return false,
            }
        }
        true
    }
}

SortedMap<K, V>::impl Eq where K: Ord, V: Eq {}

SortedMap<K, V>::impl Debug where K: Debug, V: Debug {
    debug(&this, f &mut Formatter&) FmtRes {
        f.write("SortedMap(")?
        mut first := true
        for (key, value) in this.iter() {
            if !first {
                f.write(", ")?
            }
            first = false
            key.debug(f)?
            f.write(": ")?
            value.debug(f)?
        }
        f.writeChar(')')
    }
}

/// What `SortedMap.iter` gives. `path` holds the nodes from the root to the next entry, each with the place
/// of its next one.
pub struct SortedItems<K, V>&(nodes [&]Node<K, V>, path [dyn](uint, uint))::{
    /// Adds `node` and the first children under it to the path.
    descend(&mut this, node uint) {
        mut below := node
        for {
            this.path.push((below, 0uint))
            if this.nodes[below].isLeaf() {
                break
            }
            below = this.nodes[below].children[0]
        }
    }
}

SortedMap<K, V>::{
    /// The keys with their values from the least key on, which the map is taken apart for.
    pub(crate) intoPairs(this) [dyn](K, V) {
        mut map := this
        mut pairs := [dyn](K, V).()
        if map.length > 0 {
            pairs = map.movePairs(map.root, pairs)
        }
        pairs
    }

    /// The keys from the least on, which the map is taken apart for.
    pub(crate) intoKeys(this) Remaining<K> {
        mut keys := [dyn]K.()
        for (key, _) in this.intoPairs() {
            keys.push(key)
        }
        keys.intoIter()
    }

    movePairs(&mut this, node uint, into [dyn](K, V)) [dyn](K, V) {
        mut pairs := into
        mut child := 0uint
        leaf := this.nodes[node].isLeaf()
        for this.nodes[node].entries.len() > 0 {
            if !leaf {
                pairs = this.movePairs(this.nodes[node].children[child], pairs)
                child += 1
            }
            entry := this.nodes[node].entries.removeFirst()
            pairs.push((entry.key, entry.value))
        }
        if !leaf {
            pairs = this.movePairs(this.nodes[node].children[child], pairs)
        }
        pairs
    }
}

/// `for entry in map` takes the map apart; `for entry in &map` reads it. From the least key on.
SortedMap<K, V>::impl IntoIterator<(K, V)> {
    intoIter(this) Remaining<(K, V)> => this.intoPairs().intoIter()
}

SortedItems<K, V>::impl Iterator {
    type Item := (&'This K, &'This V)

    next(&mut this) ?(&'This K, &'This V) {
        for this.path.pop() is Some((node, at)) {
            if at < this.nodes[node].entries.len() {
                this.path.push((node, at + 1))
                if !this.nodes[node].isLeaf() {
                    this.descend(this.nodes[node].children[at + 1])
                }
                return Some((&this.nodes[node].entries[at].key, &this.nodes[node].entries[at].value))
            }
        }
        None
    }
}

/// What `SortedMap.keys` gives.
pub struct SortedKeys<K, V>&(items SortedItems<K, V>&)

SortedKeys<K, V>::impl Iterator {
    type Item := &'This K

    next(&mut this) ?&'This K => match this.items.next() {
        Some((key, _)) => Some(key),
        None => None,
    }
}

/// What `SortedMap.values` gives.
pub struct SortedValues<K, V>&(items SortedItems<K, V>&)

SortedValues<K, V>::impl Iterator {
    type Item := &'This V

    next(&mut this) ?&'This V => match this.items.next() {
        Some((_, value)) => Some(value),
        None => None,
    }
}
