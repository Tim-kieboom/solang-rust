//! Globals (GRAMMAR 2.5): always `const`, optionally typed and public.

const global := 1
const limit_value u8 := 10
pub const MAX u8 := 10
pub(crate) const CRATE_NAME &str := "sol"
pub(this) const PACKAGE_ID uint := 7
const TABLE [_]int := [1, 2, 3]
const NAMES [_]&str := ["a", "b"]
const COMPUTED uint := 2 * 3 + 1
