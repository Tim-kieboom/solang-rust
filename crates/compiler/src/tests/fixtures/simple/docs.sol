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

/// A documented enum.
enum DocumentedEnum (
    /// The first.
    First,
    /// The second.
    Second = 2,
)

/// A documented global.
const DOCUMENTED uint := 1
