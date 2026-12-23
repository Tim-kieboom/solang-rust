//! Attributes (GRAMMAR 5.11): `#[name]` and `#[name(args)]` before items, fields, variants and more.
#![allow(unused)]
#![implicit(crate)]

// on items
#[inline] inlined() int => 1
#[inline]
#[cold]
stacked() int => 1

#[if(test)]
import crate.NAME

#[derive(Debug, Clone)]
pub struct Tagged(
    id int,
    #[if(debug)]
    backtrace Backtrace,
    #[skip(Debug, Serialize)] token str,
)
#[no(Serialize, Deserialize)] pub struct Secret(key str)

// on enum variants
enum Tagged3 (
    #[default] First,
    #[deprecated("use First")] Second = 2,
)

// on statements, match arms, struct-literal fields and import group items
inBodies(value int) int {
    #[allow(unused)] unused := 1
    #[allow(unused)]
    other := 2
}
