//! Attributes (GRAMMAR 5.11): `#[name]` and `#[name(args)]` before items, fields, variants and more.
#![allow(unused)]
#![implicit(crate)]

// on items
#[inline] inlined() int => 1
#[inline]
#[cold]
stacked() int => 1
#[if(test)]
import crate.items
#[derive(Debug, Clone)]
pub struct Tagged(
    id int,
    #[if(debug)]
    backtrace Backtrace,
    #[skip(Debug, Serialize)] token str,
)
#[no(Serialize, Deserialize)] pub struct Secret(key str)

// on variants and payload types
union Tagged2(
    #[display(f"{it.0}")]
    Reader(#[from] PathError),
    #[display(f"{it.0}")]
    Token(#[from] TokenFaultKind),
    #[?]
    Early(int),
    #[doc("inline")] Plain,
    Rect{#[unit("px")] w int, h int},
)

// on enum variants
enum Tagged3 (
    #[default] First,
    #[deprecated("use First")] Second = 2,
)

// on parameters
withAttributes(#[unused] a int, #[unused] b int = 1) int => a

// on methods, casts and impls inside a method block
Tagged::{
    #[inline] get(&this) int => this.id
    #[inline] This.(id int) => This{id, ..}
    #[must_use]
    consume(this) int => this.id
}
Tagged::{
    #[if(test)] impl Debug {}
    #[if(debug)] impl(Clone, Eq) {}
}

// on statements, match arms, struct-literal fields and import group items
inBodies(value int) int {
    #[allow(unused)] unused := 1
    #[allow(unused)]
    other := 2
    const_value := Tagged{
        id: 1,
        #[if(debug)]
        backtrace: here(),
    }
    return match value {
        #[cold] 0 => 1,
        #[hot]
        1 => 2,
        _ => 3,
    }
}

import crate.items.{#[if(test)] functions, methods}
