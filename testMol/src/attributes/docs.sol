//! Documentation comments (GRAMMAR 5.11): `///` before items, fields, variants, methods and parameters.
//! Consecutive lines join into one attribute; a `//!` at the top documents the file.

/// A documented function.
///
/// A second paragraph, with `code` and a fenced doc test:
///
/// ```sol
/// documented(1)
/// ```
documented(a int) int => a

/// A documented struct and its fields.
pub struct Documented(
    /// The first field.
    first int,
    /// The second field,
    /// on two lines.
    second str,
)

/// A documented union with documented variants.
union DocumentedUnion(
    /// Nothing.
    Empty,
    /// A circle.
    Circle(int),
    /// A rectangle.
    Rect{
        /// The width.
        w int,
        /// The height.
        h int,
    },
)

/// A documented enum.
enum DocumentedEnum (
    /// The first.
    First,
    /// The second.
    Second = 2,
)

/// A documented trait and its methods.
trait DocumentedTrait {
    /// Required.
    required(&this) int
    /// With a default.
    provided(&this) int => 1
}

/// Methods in a block.
Documented::{
    /// Reads the first field.
    readFirst(&this) int => this.first
    /// Reads the second field.
    readSecond(&this) str => this.second
}

/// A documented global.
const DOCUMENTED uint := 1

/// A documented alias.
type DocumentedAlias := uint

/// Parameters can carry docs.
withParameters(
    /// The left side.
    left int,
    /// The right side.
    right int,
) int => left + right
