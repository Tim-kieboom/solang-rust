//! Methods (GRAMMAR 2.3): `Type::name`, method blocks, generic heads and every `this` form.

struct Counter(count uint = 0, step uint = 1)

// visibility and modifiers
pub Counter::reset(&mut this) { this.count = 0 }
pub(crate) const Counter::capacity() uint => 100
pub(this) Counter::stepOf(&this) uint => this.step

// a method on a primitive type: a static method of its own type
u8::maximum() u8 => 255

// a method block: the `Counter::` prefix is implied inside
Counter::{
    peek(&this) uint => this.count
    bump(&mut this, by uint = 1) { this.count += by }
    pub const zero() Counter => Counter(..)
    This.(count uint) => This(count:, ..)
    This.() => This(..)
}

// several methods on one line
Counter::{ first() {}; second() {} }

struct Holder<T>(value T)

// generics are declared in the head
Holder<T>::{
    get(&this) &T => &this.value
    replace(&mut this, value T) { this.value = value }
}

// array types can be the head too
[dyn]Counter::{
    total(&this) uint => 0
}
[]Counter::lengthOf(&this) uint => this.len()
[&]Counter::firstOf(&this) uint => 0
