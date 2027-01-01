// std.iter (docs/PRELUDE.md 8): iteration. `collect`, `join` and `sum` are no methods here: typeck gathers the
// items of an iterator, and calls the function at the end of this file that fits their type.

import crate.str.{str, StringBuilder}

#[lang(iterator)]
pub trait Iterator {
    type Item
    next(&mut this) ?This.Item

    // the consumers: each asks for items until it has its answer

    fold<A, F: FnMut(A, This.Item) A>(mut this, start A, mut step F) A 
    where 
        This: Sized 
    {
        mut result := start
        for {
            item := match this.next() {
                .Some(item) => item
                None => return result
            }
            result = step(result, item)
        }
    }

    any<F: FnMut(This.Item) bool>(&mut this, mut holds F) bool {
        for {
            item := match this.next() {
                .Some(item) => item
                None => return false
            }
            if holds(item) { return true }
        }
    }

    all<F: FnMut(This.Item) bool>(&mut this, mut holds F) bool {
        for {
            item := match this.next() {
                .Some(item) => item
                None => return true
            }
            if !holds(item) { return false }
        }
    }

    // the place of the first item that `holds` says yes to, counted from zero
    position<F: FnMut(This.Item) bool>(&mut this, mut holds F) ?uint {
        mut index := 0uint
        for {
            item := match this.next() {
                .Some(item) => item
                None => return None
            }
            if holds(item) { return Some(index) }
            index += 1
        }
    }

    // the adaptors: nothing is taken until the next item is asked for

    map<B, F: FnMut(This.Item) B>(this, step F) Mapped<This, F, B> where This: Sized => Mapped(inner: this, step:)

    filter<F: FnMut(&This.Item) bool>(this, holds F) Filtered<This, F> where This: Sized => Filtered(inner: this, holds:)

    skip(this, count uint) Skipped<This> where This: Sized => Skipped(inner: this, left: count)

    // `collect` with the type named in the call

    toDynArray(this) [dyn]This.Item where This: Sized => gather(this)

    toArray(this) []This.Item where This: Sized => []This.Item.(gather(this))

    count(mut this) uint where This: Sized {
        mut count := 0uint
        for this.next() is Some(_) {
            count += 1
        }
        count
    }
    
}

/// What a `for` loop goes through: `intoIter` takes the value and gives the iterator of its items.
#[lang(into_iterator)]
pub trait IntoIterator<T> {
    intoIter(this) impl Iterator<Item = T> where This: Sized
}

/// What `sum` adds up: a number.
pub trait Summand {
    addTo(&this, total This) This where This: Sized
}

pub trait Cap {
    cap(&this) uint
}

pub trait Len {
    len(&this) uint
    isEmpty(&this) bool => this.len() == 0
    isNotEmpty(&this) bool => this.len() != 0
}

// what `map` gives: each item of `inner` as `step` makes it
pub struct Mapped<I, F, B>(inner I, step F)::
where 
    I: Iterator, 
    F: FnMut(I.Item) B 
{
    impl Iterator {
        type Item := B

        next(&mut this) ?B {
            item := match this.inner.next() {
                .Some(item) => item
                None => return None
            }
            step := &mut this.step
            Some(step(item))
        }
    }
}


// what `filter` gives: the items of `inner` that `holds` says yes to
pub struct Filtered<I, F>(inner I, holds F)::
where 
    I: Iterator, 
    F: FnMut(&I.Item) bool
{
    impl Iterator {
        type Item := I.Item

        next(&mut this) ?I.Item {
            for {
                item := match this.inner.next() {
                    .Some(item) => item
                    None => return None
                }
                holds := &mut this.holds
                if holds(&item) { return Some(item) }
            }
        }
    }
}

// what `skip` gives: the items of `inner` after the first `left`
pub struct Skipped<I>(inner I, left uint)::
where 
    I: Iterator 
{
    impl Iterator {
        type Item := I.Item

        next(&mut this) ?I.Item {
            for this.left > 0uint {
                this.left -= 1
                match this.inner.next() {
                    .Some(_) => {}
                    None => return None
                }
            }
            this.inner.next()
        }
    }
}

// what `windows` gives: each run of `size` neighbours of `of`
pub struct Windows<T>&(
    pub(crate) of &[..]T, 
    pub(crate) size uint, 
    pub(crate) at uint,
)::{
    impl Iterator {
        type Item := [&]T

        next(&mut this) ?[&]T {
            if this.at + this.size > this.of.len() {
                return None
            }
            from := this.at
            this.at += 1
            Some(&this.of[from..from + this.size])
        }
    }
}

// what a generator (GRAMMAR 5.7) calls: its items in a `[dyn]T`, which an array cast may go on with

#[lang(gather)]
pub(crate) gather<I: Iterator>(source I) [dyn]I.Item {
    mut array := [dyn]I.Item.()
    for item in source { array.push(item) }
    array
}

#[lang(gatherEach)]
pub(crate) gatherEach<I: Iterator, T, F: FnMut(I.Item) T>(source I, mut body F) [dyn]T {
    mut array := [dyn]T.()
    for item in source { array.push(body(item)) }
    array
}

#[lang(gatherCounted)]
pub(crate) gatherCounted<I: Iterator, T, F: FnMut(uint, I.Item) T>(source I, mut body F) [dyn]T {
    mut array := [dyn]T.()
    mut at := 0uint
    for item in source {
        array.push(body(at, item))
        at += 1
    }
    array
}

// what `join` and `sum` call with the items gathered, which they take so that nothing is borrowed after them:
// there is one for each depth of references that items come in

#[lang(joinTexts)]
pub(crate) joinTexts(texts [dyn]str, separator &str) str {
    mut built := StringBuilder.()
    for at in 0uint..texts.len() {
        if at > 0uint { built.pushStr(separator) }
        built.pushStr(&texts[at])
    }
    str.(built)
}

#[lang(joinRefs)]
pub(crate) joinRefs(texts [dyn]&str, separator &str) str {
    mut built := StringBuilder.()
    for at in 0uint..texts.len() {
        if at > 0uint { built.pushStr(separator) }
        built.pushStr(texts[at])
    }
    str.(built)
}

#[lang(joinRefRefs)]
pub(crate) joinRefRefs(texts [dyn]&&str, separator &str) str {
    mut built := StringBuilder.()
    for at in 0uint..texts.len() {
        if at > 0uint { built.pushStr(separator) }
        built.pushStr(*texts[at])
    }
    str.(built)
}

#[lang(sumValues)]
pub(crate) sumValues<T: Summand>(items [dyn]T, zero T) T {
    mut total := zero
    for at in 0uint..items.len() {
        total = items[at].addTo(total)
    }
    total
}

#[lang(sumRefs)]
pub(crate) sumRefs<T: Summand>(items [dyn]&T, zero T) T {
    mut total := zero
    for at in 0uint..items.len() {
        total = items[at].addTo(total)
    }
    total
}

// what `enumerate` gives: each item of `inner` with its place, counted from zero
pub struct Enumerate<I>(inner I, index uint)

Enumerate<I>::where I: Iterator {
    impl Iterator {
        type Item := (uint, I.Item)

        next(&mut this) ?(uint, I.Item) {
            if this.inner.next() is Some(item) {
                index := this.index
                this.index += 1
                return Some((index, item))
            }
            None
        }
    }
}

#[lang(enumerate)]
pub(crate) enumerate<I: Iterator>(inner I) Enumerate<I> => Enumerate(inner:, index: 0)

// `a..b`: what is left to count is from `start` up to `end`
#[lang(range)]
pub struct Range<T>(pub start T, pub end T)

// `..`: everything
#[lang(rangeFull)]
pub struct RangeFull()

// `a..=b`: `done` says that `end` was given, since nothing comes after the largest value of a type
#[lang(rangeInclusive)]
pub struct RangeInclusive<T>(pub start T, pub end T, done bool)
