#![strict(critical)]
// Fingerprints of entries, for an audit trail: the same lines and memo give the same fingerprint.
//
// The package is `critical`. FNV-1a is defined with wrapping multiplication, so that costs nothing here: `*%` says
// exactly what the algorithm means (GRAMMAR 12.4), where a plain `*` would be `UnprovenOverflow`.

import crate.ledger.Entry

pub const OFFSET u64 := 0xcbf2_9ce4_8422_2325
const PRIME u64 := 0x0000_0100_0000_01b3

pub const fnv1a(bytes [&]u8) u64
    ensures bytes.isEmpty() implies result == OFFSET
{
    more(OFFSET, bytes)
}

// A hash has no honest per-call contract: what matters is that equal entries hash equal. The property
// test `equalEntriesHashEqual` says so and covers this function for `contracts` (12.7).
pub const fingerprint(entry &Entry) u64 {
    mut h := OFFSET
    for line in entry.lines() {                         // a slice is `Finite`
        h = more(h, &u32.(line.account).toLeBytes())
        h = more(h, &line.amount.cents.toLeBytes())     // the bytes of an `i64`: no lossy cast to `u64`
        h = more(h, [..]u8.(<&str>.(line.amount.currency)))
    }
    more(h, [..]u8.(&entry.memo))
}

// Not `pub`: `contracts` covers only the API.
const more(mut h u64, bytes [&]u8) u64 {
    for b in bytes {
        h = (h ^ u64.(*b)) *% PRIME
    }
    h
}
