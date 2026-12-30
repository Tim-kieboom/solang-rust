// Fingerprints of entries, for an audit trail: the same lines and memo give the same fingerprint.
//
// FNV-1a is defined with wrapping multiplication, so `wrappingMul` says exactly what the algorithm means.

import crate.ledger.Entry

pub const OFFSET u64 := 0xcbf2_9ce4_8422_2325
const PRIME u64 := 0x0000_0100_0000_01b3

pub const fnv1a(bytes [&]u8) u64 => more(OFFSET, bytes)

// Equal entries hash equal; the tests check it.
pub const fingerprint(entry &Entry) u64 {
    mut h := OFFSET
    for line in entry.lines() {
        h = more(h, &u32.(line.account).toLeBytes())
        h = more(h, &line.amount.cents.toLeBytes())     // the bytes of an `i64`: no lossy cast to `u64`
        h = more(h, [..]u8.(<&str>.(line.amount.currency)))
    }
    more(h, [..]u8.(&entry.memo))
}

const more(mut h u64, bytes [&]u8) u64 {
    for b in bytes {
        h = (h ^ u64.(*b)).wrappingMul(PRIME)
    }
    h
}
