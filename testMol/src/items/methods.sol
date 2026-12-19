//! Methods (GRAMMAR 2.3): `Type::name`, method blocks, generic heads and every `this` form.

struct Counter(count uint = 0, step uint = 1)

// one method per declaration
Counter::current(&this) uint => this.count
Counter::advance(&mut this) { this.count += this.step }
Counter::consume(mut this) uint { this.count += 1; this.count }
Counter::starting(count uint) Counter => Counter{count, ..}
Counter::borrowed<'a>(&'a this) &'a uint => &this.count

// visibility and modifiers
pub Counter::reset(&mut this) { this.count = 0 }
pub(crate) const Counter::capacity() uint => 100
pub(this) Counter::stepOf(&this) uint => this.step

// generics on the method and a where clause
Counter::mapped<U>(&this, function Fn(uint) U) U => function(this.count)
Counter::combined<U>(&this, other U) U where U: Copy => other

// a method on a primitive type: a static method of its own type
u8::maximum() u8 => 255

// a method block: the `Counter::` prefix is implied inside
Counter::{
    peek(&this) uint => this.count
    bump(&mut this, by uint = 1) { this.count += by }
    pub const zero() Counter => Counter{..}
    This.(count uint) => This{count, ..}
    This.() => This{..}
}

// several methods on one line
Counter::{ first() {}; second() {} }

struct Holder<T>(value T)

// generics are declared in the head
Holder<T>::{
    get(&this) &T => &this.value
    replace(&mut this, value T) { this.value = value }
}

// a where clause on the whole block
Holder<T>::where T: Default {
    fresh() This => This{value: T.(), ..}
}

// array types can be the head too
[dyn]Counter::{
    total(&this) uint => 0
}
[]Counter::lengthOf(&this) uint => this.len()
[&]Counter::firstOf(&this) uint => 0

// consuming and rebinding
Holder<T>::into(mut this) T => this.value
