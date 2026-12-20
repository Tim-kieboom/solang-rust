//! Black-box tests (GRAMMAR 2.1): this folder is a package of its own and sees only the `pub` items of the crate.

import crate.simple

#[test]
addsTwoNumbers() { assertEq(items.addBlock(1, 2), 3) }
