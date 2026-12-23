// `hash` is `critical`, but test files are checked at `standard` at most (S14): assertions panic by design.

#[test]
emptyInputIsTheOffset() {
    assertEq(fnv1a(b""), OFFSET)
}

#[test]
knownVector() {
    assertEq(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c)       // the published FNV-1a 64-bit value for "a"
}

// The specification `fingerprint` does not have as a contract (12.7). `Entry` comes from the hand-written
// `Arbitrary` in `ledger`'s tests.
#[property(covers: crate.hash.fingerprint)]
equalEntriesHashEqual(e Entry) {
    assertEq(fingerprint(&e), fingerprint(&e.clone()))
}
