//! Type casts (GRAMMAR 2.4): `Type.(value)`, `Type.()`, cast definitions and array casts.

struct Meters(value f64)
struct Wrapper<T>(inner T)
struct Bag<T>(items [dyn]T)
union Parsed(Number(int), Text(str))

// single-argument cast and the default value
pub Meters::This.(value f64) => This{value}
Meters::This.() => This{value: 0.0}

// generics come from the head or from the cast itself
Wrapper<T>::This.(inner T) => This{inner}
Parsed::This.<F: Into<int>>(from F) => This.Number(from.into())

// inside a method block the `Type::` prefix is implied
Meters::{
    pub This.(text str) => This{value: parseFloat(text)}
    value(&this) f64 => this.value
}

// array casts: `Bag.[1, 2, 3]`
Bag<T>::This.[array T] => This.fromIter(array)
Bag<T>::This.[array T impl Len] => This.fromArray(array)
Bag<T>::{
    This.[items T] => This.fromIter(items)
}

// using casts
useCasts() {
    letter := int.('a')
    zero := int.()
    meters := Meters.(2.5)
    empty := Meters.()
    boxed := Wrapper<int>.(1)
    bag := Bag<int>.[1, 2, 3]
    inferred := Bag.[1, 2, 3]
}
