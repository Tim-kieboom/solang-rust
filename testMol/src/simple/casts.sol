//! Type casts (GRAMMAR 2.4): `Type.(value)`, `Type.()`, cast definitions and array casts.

struct Meters(value f64)
struct Wrapper<T>(inner T)
struct Bag<T>(items [dyn]T)
union Parsed(Number(int), Text(str))

// single-argument cast and the default value
pub Meters::This.(value f64) => This{value}
Meters::This.() => This{value: 0.0}

// inside a method block the `Type::` prefix is implied
Meters::{
    pub This.(text str) => This{value: parseFloat(text)}
    value(&this) f64 => this.value
}

// using casts
useCasts() {
    letter := int.('a')
    zero := int.()
    meters := Meters.(2.5)
    empty := Meters.()
    boxed := Wrapper<int>.(1)
}
