//! A tour of sol syntax. Every folder under `src/` is a package that shows one kind of syntax:
//!
//! - `items`: functions, methods, casts, globals, type declarations, structs, unions, enums, traits
//! - `types`: references, slices, lifetimes, generics, function types
//! - `statements`: declarations, assignments, returns, nested functions, terminators
//! - `expressions`: literals, operators, calls, postfix, control flow, constructors, closures, variants
//! - `patterns`: `match`, `is` and destructuring
//! - `attributes`: doc comments, attributes, test and benchmark files
//! - `advanced`: syntax that is parsed but not supported yet (impl, unsafe, compile-time, extern, async)

// every import form: a package, a group, `this`, `as`, a glob, a re-export
// import (
//     crate.items
//     crate.items.{this, Data, Color as Colour}
//     crate.types
//     crate.statements.*
//     crate.expressions.{this, pick as choose}
// )
// import .patterns
// import crate.attributes as docs
// pub import .advanced
// pub(crate) import crate.items.{Shape}
import crate.simple

// globals are always `const`
const global := 1
pub const NAME &str := "main"

pub main() {
    total := items.addBlock(1, 2)
    tripled := items.scaled(total, by: 3)
    greeting := f"{NAME}: {total} {tripled}"
    items.greet(greeting)

    lines := ["a", "b"]
    for index, line in lines {
        print(f"{index}: {line}")
    }

    result := match total {
        0 => "zero",
        1..=9 => "few",
        _ => "many",
    }

    return
}
